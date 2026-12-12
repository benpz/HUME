//! The slot arenas each object kind is stored in, and how a slot is
//! allocated, freed and reused.

use super::*;

/// One arena slot. A free slot keeps the generation of the object it last
/// held, so a handle to that object does not match the slot's next object.
pub(super) enum Slot<T> {
    Free { generation: u32 },
    Occupied(Live<T>),
}

impl<T: Object> Slot<T> {
    /// Frees the slot if it holds an object, taking that object's bytes
    /// off `live_bytes` and handing its payload's storage to `spare`. It
    /// stays inline in the sweep loops, which run it on every slot.
    #[inline(always)]
    pub(super) fn free(&mut self, live_bytes: &mut usize, spare: &mut Pools) {
        let Slot::Occupied(live) = self else {
            return;
        };
        *live_bytes -= live.object.bytes();
        let generation = live.generation;
        if let Slot::Occupied(live) = mem::replace(self, Slot::Free { generation }) {
            live.object.give_storage(spare);
        }
    }
}

/// An occupied slot's object and what the slot keeps beside it.
pub(super) struct Live<T> {
    pub(super) generation: u32,
    /// Whether the object is a literal constant, which a program must not
    /// change. Set by [`Heap::freeze`], never cleared. It costs a slot no
    /// memory: it fills the padding beside `generation`.
    pub(super) immutable: bool,
    object: T,
}

/// One arena's slots.
pub(super) struct Arena<T> {
    /// The heap the arena belongs to.
    pub(super) owner: Owner,
    pub(super) slots: Vec<Slot<T>>,
    pub(super) reclaim: Reclaim,
    /// The generation a slot appended past the end starts at: above every
    /// generation a released slot held, so no handle to an object it held
    /// matches the slot's next object.
    pub(super) fresh_generation: u32,
}

impl<T> Arena<T> {
    pub(super) fn new(owner: Owner) -> Self {
        Self {
            owner,
            slots: Vec::new(),
            reclaim: Reclaim::default(),
            fresh_generation: 0,
        }
    }

    /// The live slot `slot` names. Panics if another heap made `slot` or its
    /// object has been swept.
    #[inline(always)]
    pub(super) fn live(&self, slot: SlotRef) -> &Live<T> {
        at(&self.slots, self.owned_index(slot)).live(slot.generation)
    }

    /// The live slot `slot` names, to change. Panics as `live` does.
    fn live_mut(&mut self, slot: SlotRef) -> &mut Live<T> {
        let index = self.owned_index(slot);
        at_mut(&mut self.slots, index).live_mut(slot.generation)
    }

    /// The object `slot` names. Panics as `live` does.
    #[inline]
    pub(super) fn get(&self, slot: SlotRef) -> &T {
        &self.live(slot).object
    }

    /// Marks the object of `slot` immutable and returns it the first time.
    /// Panics as `live` does.
    pub(super) fn freeze(&mut self, slot: SlotRef) -> Option<&T> {
        let live = self.live_mut(slot);
        (!mem::replace(&mut live.immutable, true)).then_some(&live.object)
    }

    /// The index of `slot`. Panics if another heap made `slot`.
    #[inline]
    fn owned_index(&self, slot: SlotRef) -> usize {
        assert!(
            slot.owner == self.owner,
            "access through a handle from another heap"
        );
        slot.index as usize
    }

    /// Marks the object of `slot` and returns it the first time it is
    /// marked. Panics as `live` does.
    pub(super) fn mark(&mut self, slot: SlotRef) -> Option<&T> {
        let index = self.owned_index(slot);
        let live = at(&self.slots, index).live(slot.generation);
        self.reclaim.mark(index).then_some(&live.object)
    }

    /// The object of `slot` when `reach` marks it the first time or enters
    /// it. Panics as `live` does.
    pub(super) fn reach(&mut self, slot: SlotRef, reach: Reach) -> Option<&T> {
        match reach {
            Reach::Mark => self.mark(slot),
            Reach::Enter => Some(self.get(slot)),
        }
    }
}

impl<T> Slot<T> {
    /// The slot's object and what it keeps, when it holds the object
    /// allocated in `generation`. Panics otherwise.
    #[inline]
    pub(super) fn live(&self, generation: u32) -> &Live<T> {
        match self {
            Self::Occupied(live) if live.generation == generation => live,
            _ => swept(),
        }
    }

    /// As [`Slot::live`], to change.
    fn live_mut(&mut self, generation: u32) -> &mut Live<T> {
        match self {
            Self::Occupied(live) if live.generation == generation => live,
            _ => swept(),
        }
    }
}

impl<T: Object> Arena<T> {
    /// Runs `change` on the object `slot` names and moves `live_bytes` by
    /// what it grew or shrank the object's payload. With [`Arena::store`],
    /// [`Arena::change_from`] and [`Arena::change_each`], the only mutable
    /// access to an arena's objects, so `live_bytes` stays the sum of the
    /// occupied slots' bytes, and every write to an old object that
    /// [`Object::REFERS`] is noted for the next young collection. Panics as
    /// `live` does.
    pub(super) fn change<R>(
        &mut self,
        slot: SlotRef,
        live_bytes: &mut usize,
        change: impl FnOnce(&mut T) -> R,
    ) -> R {
        let index = self.owned_index(slot);
        let live = at_mut(&mut self.slots, index).live_mut(slot.generation);
        if T::REFERS {
            self.reclaim.remember(index);
        }
        accounted(&mut live.object, live_bytes, change)
    }

    /// Makes a write a program asks for to the object `slot` names, in one
    /// access of it: refuses the write when `fits` says the object has no
    /// such element, then when the object is a literal constant, and
    /// otherwise runs `change` as [`Arena::change`] does. Panics as `live`
    /// does.
    #[inline]
    pub(super) fn store(
        &mut self,
        slot: SlotRef,
        live_bytes: &mut usize,
        fits: impl FnOnce(&T) -> bool,
        change: impl FnOnce(&mut T),
    ) -> Result<(), Refused> {
        let index = self.owned_index(slot);
        let live = at_mut(&mut self.slots, index).live_mut(slot.generation);
        if !fits(&live.object) {
            return Err(Refused::PastEnd);
        }
        if live.immutable {
            return Err(Refused::Immutable);
        }
        if T::REFERS {
            self.reclaim.remember(index);
        }
        accounted(&mut live.object, live_bytes, change);
        Ok(())
    }

    /// As [`Arena::change`] on the object `target` names, with the object
    /// `source` names to read, or `None` when both name one object. Panics
    /// as `live` does for either.
    pub(super) fn change_from<R>(
        &mut self,
        target: SlotRef,
        source: SlotRef,
        live_bytes: &mut usize,
        change: impl FnOnce(&mut T, Option<&T>) -> R,
    ) -> R {
        let (target_index, source_index) = (self.owned_index(target), self.owned_index(source));
        if target_index == source_index {
            self.live(source);
            return self.change(target, live_bytes, |object| change(object, None));
        }
        // Two indices that differ fail only past the end, at a released slot.
        let Ok([to, from]) = self.slots.get_disjoint_mut([target_index, source_index]) else {
            swept()
        };
        let from = &from.live(source.generation).object;
        if T::REFERS {
            self.reclaim.remember(target_index);
        }
        accounted(
            &mut to.live_mut(target.generation).object,
            live_bytes,
            |object| change(object, Some(from)),
        )
    }

    /// Runs `change` on every occupied slot's object, moving `live_bytes`
    /// as [`Arena::change`] does.
    pub(super) fn change_each(&mut self, live_bytes: &mut usize, mut change: impl FnMut(&mut T)) {
        for (index, slot) in self.slots.iter_mut().enumerate() {
            if let Slot::Occupied(live) = slot {
                if T::REFERS {
                    self.reclaim.remember(index);
                }
                accounted(&mut live.object, live_bytes, &mut change);
            }
        }
    }

    /// Stores `object` and adds its bytes to `live_bytes`. Inline where a
    /// free slot takes the object, so the caller hands it over and gets the
    /// handle back in registers.
    #[inline]
    pub(super) fn alloc(&mut self, live_bytes: &mut usize, object: T) -> SlotRef {
        *live_bytes += object.bytes();
        let Some(index) = self.reclaim.take_free() else {
            return self.append(object);
        };
        let slot = &mut self.slots[index as usize];
        let Slot::Free { generation } = *slot else {
            unreachable!("the free list names free slots");
        };
        let generation = generation.wrapping_add(1);
        *slot = Slot::Occupied(Live {
            generation,
            immutable: false,
            object,
        });
        SlotRef {
            owner: self.owner,
            index,
            generation,
        }
    }

    /// Stores `object` in a new slot past the last one.
    #[inline(never)]
    fn append(&mut self, object: T) -> SlotRef {
        let index = u32::try_from(self.slots.len()).expect("an arena's slot indices fit a u32");
        let generation = self.fresh_generation;
        self.slots.push(Slot::Occupied(Live {
            generation,
            immutable: false,
            object,
        }));
        SlotRef {
            owner: self.owner,
            index,
            generation,
        }
    }
}
