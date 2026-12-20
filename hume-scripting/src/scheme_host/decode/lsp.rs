//! Decoding the arguments of the LSP editor functions.

use super::*;

/// A feature symbol, or `None` for `#f`.
pub(in crate::scheme_host) fn feature(
    heap: &Heap,
    value: Value,
    parameter: &str,
) -> Result<Option<LspFeature>, Error> {
    optional(value, |feature| {
        symbol_of(heap, feature, parameter, &LspFeature::NAMED)
    })
}

/// The server name the string `value` spells.
pub(in crate::scheme_host) fn server_name(
    heap: &Heap,
    value: Value,
    parameter: &str,
) -> Result<ServerName, Error> {
    let text = string(heap, value, parameter)?;
    parse_server_name(&text, parameter).map_err(libraries::raise)
}

/// What `lsp-stop!` and `lsp-restart!` act on: a server value (that running
/// server), a buffer or pane value whose buffer is open (every server
/// attached to the buffer), or a server name as a string or symbol (every
/// running instance of it).
pub(in crate::scheme_host) fn server_target(
    ctx: &mut ScriptCtx<'_>,
    heap: &Heap,
    value: Value,
    parameter: &str,
) -> Result<LspServerTarget, Error> {
    if let Some(server) = heap.opaque::<ServerRef>(value) {
        return Ok(LspServerTarget::Server(server.id));
    }
    if let Ok(buffer) = super::buffer(heap, value, parameter) {
        return live_buffer_of(ctx, buffer, parameter).map(LspServerTarget::Buffer);
    }
    let name = match value {
        Value::String(_) | Value::Symbol(_) => string(heap, value, parameter)?,
        _ => {
            return Err(refuse(
                parameter,
                "a server, a buffer, a pane or a server name",
                value,
            ));
        }
    };
    parse_server_name(&name, parameter)
        .map(LspServerTarget::Name)
        .map_err(libraries::raise)
}

/// The entries of the server list `value`, or `None` for `#f`, which clears
/// the list. An entry is a server name, or a hashmap with a `name` and at
/// most one of `only-features` and `except-features`, a list of feature
/// symbols. An error names the list `parameter`.
pub(in crate::scheme_host) fn server_list(
    heap: &Heap,
    value: Value,
    parameter: &str,
) -> Result<Option<Vec<ListEntry>>, Error> {
    optional(value, |entries| {
        list(heap, entries, parameter)?
            .into_iter()
            .map(|item| server_list_entry(heap, item, parameter))
            .collect()
    })
}

fn server_list_entry(heap: &Heap, item: Value, parameter: &str) -> Result<ListEntry, Error> {
    if !matches!(item, Value::Hashmap(_)) {
        return list_entry(server_name(heap, item, parameter)?, None, None)
            .map_err(libraries::raise);
    }
    let [name, only, except] = entry(heap, item, &parameter, SERVER_ENTRY_KEYS)?;
    let name = server_name(heap, name.required()?, parameter)?;
    let features = |slot: Slot<'_>| -> Result<Option<LspFeatureSet>, Error> {
        slot.optional()
            .map(|set| {
                let label = slot.label();
                list(heap, set, &label)?
                    .into_iter()
                    .map(|feature| name_of(heap, feature, &label, &LspFeature::NAMED))
                    .collect()
            })
            .transpose()
    };
    list_entry(name, features(only)?, features(except)?).map_err(libraries::raise)
}

/// The params of `lsp-request-all!`: the params every server receives, or a
/// list of `(server . params)` pairs giving each named server its own.
pub(in crate::scheme_host) fn request_params(
    heap: &Heap,
    value: Value,
    parameter: &str,
) -> Result<RequestParams, Error> {
    if !matches!(value, Value::EmptyList | Value::Pair(_)) {
        return params(heap, value, parameter).map(RequestParams::Shared);
    }
    list(heap, value, parameter)?
        .into_iter()
        .map(|item| {
            let refused = || refuse(parameter, "each entry to be (server . params)", item);
            let Value::Pair(pair) = item else {
                return Err(refused());
            };
            let server = heap
                .opaque::<ServerRef>(heap.car(pair))
                .cloned()
                .ok_or_else(refused)?;
            Ok((server, params(heap, heap.cdr(pair), parameter)?))
        })
        .collect::<Result<_, Error>>()
        .map(RequestParams::PerServer)
}
