//! The zoom flag over a tab's tiled layout. Its fields are private to this
//! module, so `FocusedLayout` writes the tiled layout only through
//! [`Zoom::change`] or [`Zoom::try_change`], and every change that goes
//! through ends the zoom.

use super::TiledLayout;

#[derive(Debug, PartialEq)]
pub(super) struct Zoom {
    tiled: TiledLayout,
    zoomed: bool,
}

impl Zoom {
    /// `tiled`, unzoomed.
    pub(super) fn new(tiled: TiledLayout) -> Self {
        Self {
            tiled,
            zoomed: false,
        }
    }

    pub(super) fn tiled(&self) -> &TiledLayout {
        &self.tiled
    }

    pub(super) fn into_tiled(self) -> TiledLayout {
        self.tiled
    }

    pub(super) fn is_zoomed(&self) -> bool {
        self.zoomed
    }

    pub(super) fn toggle(&mut self) {
        self.zoomed = !self.zoomed;
    }

    /// Apply a change that always goes through, and end the zoom.
    pub(super) fn change<T>(&mut self, f: impl FnOnce(&mut TiledLayout) -> T) -> T {
        self.zoomed = false;
        f(&mut self.tiled)
    }

    /// Apply a change that may be refused. A refused change leaves the
    /// tiled layout as it was, so it keeps the zoom.
    pub(super) fn try_change<T, E>(
        &mut self,
        f: impl FnOnce(&mut TiledLayout) -> Result<T, E>,
    ) -> Result<T, E> {
        let changed = f(&mut self.tiled)?;
        self.zoomed = false;
        Ok(changed)
    }
}
