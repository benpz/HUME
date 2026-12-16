//! Register content reads/writes.

/// Register reads.
pub trait RegisterReads {
    /// Contents of `name` as one string per selection, or `None` when the
    /// register is empty or is the black hole.
    ///
    /// `&mut self` because the clipboard register (`'c'`) may need to read
    /// the live OS clipboard.
    fn read_register(&mut self, name: char) -> Option<Vec<String>>;
}

/// Register writes.
pub trait RegisterWrites {
    /// Store `values` in register `name`. Routes exactly like a keyboard
    /// write: `'k'` pushes onto the kill ring (stamped for smart-paste, same
    /// as `"ky`), `'c'` mirrors to the OS clipboard, `'b'` discards silently.
    /// Values with no text push nothing onto the kill ring and empty any
    /// other register.
    fn write_register(&mut self, name: char, values: Vec<String>);
}

/// Register content reads/writes, accessed through [`EditorHost::registers`](super::EditorHost::registers).
///
/// A register holds one string per selection captured at yank time. A
/// recorded macro is text too: one string, its keys in key-stream notation.
pub trait RegisterHost: RegisterReads + RegisterWrites {}

impl<T: RegisterReads + RegisterWrites + ?Sized> RegisterHost for T {}
