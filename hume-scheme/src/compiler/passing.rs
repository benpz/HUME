//! Which values a jump passes as arguments: each local's uses, and the
//! order its passed values are moved in.

use super::*;

/// A use, by the operand at `operand` of a jump, of the parameter at
/// `parameter` of the jump's loop, another one than its own, kept in a
/// register: a read, or an assignment when `assigns`.
#[derive(Clone, Copy)]
pub(super) struct Use {
    operand: usize,
    parameter: usize,
    assigns: bool,
}

/// How an argument of a jump reaches its parameter's register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Passed {
    /// Its operand is evaluated into the register.
    Direct,
    /// Its operand is evaluated into a temporary, which moves to the
    /// register once every operand is evaluated: an operand evaluated
    /// later uses the parameter.
    Staged,
    /// Its operand is the parameter, which keeps its value.
    Kept,
}

/// The order a jump evaluates its `count` operands in, with how each one's
/// value reaches its parameter. `kept` says of an operand whether it is its
/// own parameter, and `uses`, grouped by operand, what the operands use of
/// the other parameters. Left to right, an argument is staged when an
/// operand after it uses its parameter. With `reorder`, an operand whose
/// parameter no operand still to evaluate uses goes first, so an argument
/// is staged only when the operands read each other's parameters in a ring.
pub(super) fn passing(
    count: usize,
    kept: impl Fn(usize) -> bool,
    uses: &[Use],
    reorder: bool,
) -> Vec<(usize, Passed)> {
    debug_assert!(uses.is_sorted_by_key(|used| used.operand));
    // A parameter that keeps its value is still there for a later read.
    let blocks = |used: &Use| used.assigns || !kept(used.parameter);
    // How many uses by operands still to evaluate each parameter has, and
    // `None` once its own operand is evaluated.
    let mut blockers = vec![Some(0_usize); count];
    for used in uses.iter().filter(|used| blocks(used)) {
        *blockers[used.parameter].get_or_insert_default() += 1;
    }
    let mut ready: Vec<usize> = (0..count)
        .rev()
        .filter(|&position| reorder && blockers[position] == Some(0))
        .collect();
    let mut leftmost = 0;
    let mut order = Vec::with_capacity(count);
    loop {
        let position = match ready.pop() {
            Some(position) => position,
            None => {
                while blockers.get(leftmost) == Some(&None) {
                    leftmost += 1;
                }
                if leftmost == count {
                    return order;
                }
                leftmost
            }
        };
        let passed = match blockers[position].take() {
            None => continue,
            Some(0) if kept(position) => Passed::Kept,
            Some(0) => Passed::Direct,
            Some(_) => Passed::Staged,
        };
        order.push((position, passed));
        let first = uses.partition_point(|used| used.operand < position);
        for used in uses[first..]
            .iter()
            .take_while(|used| used.operand == position)
            .filter(|used| blocks(used))
        {
            if let Some(left) = &mut blockers[used.parameter] {
                *left -= 1;
                if reorder && *left == 0 {
                    ready.push(used.parameter);
                }
            }
        }
    }
}

/// One step of the walk of [`uses`].
enum UsesStep {
    Visit(NodeId),
    /// The operand at `position` of the jump `jump` to the loop `target`
    /// starts.
    Open {
        target: NodeId,
        jump: NodeId,
        position: usize,
    },
    /// The operand that opened last of a jump to the loop `target` ends.
    Close(NodeId),
}

/// What the operands of each jump of `ast` use of the parameters of the
/// jump's loop that are kept in registers, by jump, grouped by operand in
/// order. One walk of the form finds them all: a jump is in a tail
/// position of its loop's body and its operands are not, so the walk is in
/// at most one operand of the jumps to a loop.
pub(super) fn uses(ast: &Ast) -> FxHashMap<NodeId, Vec<Use>> {
    let mut uses: FxHashMap<NodeId, Vec<Use>> = FxHashMap::default();
    // The loop and the position of each parameter kept in a register.
    let mut parameters: FxHashMap<BindingId, (NodeId, usize)> = FxHashMap::default();
    // The operand of a jump each loop is in, with the jump.
    let mut open: FxHashMap<NodeId, (NodeId, usize)> = FxHashMap::default();
    let mut steps: Vec<UsesStep> = ast
        .lambda(LambdaId::TOP_LEVEL)
        .clauses
        .as_slice()
        .iter()
        .flat_map(|clause| &clause.body)
        .rev()
        .map(|&node| UsesStep::Visit(node))
        .collect();
    while let Some(step) = steps.pop() {
        let node = match step {
            UsesStep::Visit(node) => node,
            UsesStep::Open {
                target,
                jump,
                position,
            } => {
                open.insert(target, (jump, position));
                continue;
            }
            UsesStep::Close(target) => {
                open.remove(&target);
                continue;
            }
        };
        if let Some(binding) = ast.names(node)
            && let Some(&(target, parameter)) = parameters.get(&binding)
            && let Some(&(jump, operand)) = open.get(&target)
            && parameter != operand
        {
            uses.entry(jump).or_default().push(Use {
                operand,
                parameter,
                assigns: matches!(ast.node(node).kind, NodeKind::Set { .. }),
            });
        }
        match &ast.node(node).kind {
            NodeKind::Loop {
                parameters: bound, ..
            } => {
                for (position, &binding) in bound.iter().enumerate() {
                    if let Storage::Register { .. } = ast.binding(binding).storage {
                        parameters.insert(binding, (node, position));
                    }
                }
            }
            &NodeKind::Jump {
                target,
                ref operands,
            } => {
                for (position, &operand) in operands.iter().enumerate().rev() {
                    steps.push(UsesStep::Close(target));
                    steps.push(UsesStep::Visit(operand));
                    steps.push(UsesStep::Open {
                        target,
                        jump: node,
                        position,
                    });
                }
                continue;
            }
            _ => {}
        }
        steps.extend(ast.children(node).rev().map(UsesStep::Visit));
    }
    uses
}

#[cfg(test)]
mod tests;
