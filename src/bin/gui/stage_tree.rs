//! Rows nested under a Stage list entry, each with a show/hide eye: the
//! Results stage's slices (#106) and the Geometry stage's pieces (#107). A
//! child row's id carries its stage and its own id, so the Stage list's
//! events say which stage's child they are for.
use solidcraft_ui_kit as kit;

/// Child row ids start here; stage rows are their index below it.
const CHILD: u64 = 1 << 40;

/// One row under a stage.
pub(super) struct Child<'a> {
    pub stage: usize,
    /// The child's own id within its stage.
    pub id: u32,
    /// 1 under the stage; 2 under another child (a boundary region under
    /// the fluid region).
    pub depth: usize,
    pub label: &'a str,
    pub visible: bool,
    pub selected: bool,
    /// A short state the row's tooltip says, with a warning mark (for
    /// example a slice that misses the fluid).
    pub warning: Option<&'a str>,
    /// The row's right-click menu.
    pub menu: kit::browser::NodeMenu<'a>,
}

/// What a Stage list row id stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Stage(usize),
    Child { stage: usize, id: u32 },
}

pub(super) fn child_id(stage: usize, id: u32) -> u64 {
    CHILD + ((stage as u64) << 32) + id as u64
}

pub(super) fn target(id: u64) -> Target {
    if id < CHILD {
        Target::Stage(id as usize)
    } else {
        let rest = id - CHILD;
        Target::Child {
            stage: (rest >> 32) as usize,
            id: rest as u32,
        }
    }
}

/// The kit row for `child`, one level in, with its eye.
pub(super) fn node<'a>(child: &Child<'a>, key: &'a str) -> kit::browser::Node<'a> {
    kit::browser::Node {
        id: child_id(child.stage, child.id),
        key,
        row: kit::Row {
            depth: child.depth,
            label: child.label,
            name: true,
            icon: "",
            eye: Some(child.visible),
            dim: !child.visible,
            selected: child.selected,
            tip: child.warning,
            status: child.warning.map(|_| kit::Status::Warning),
            ..Default::default()
        },
        menu: child.menu,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_ids_carry_their_stage_and_never_meet_stage_rows() {
        for stage in [0, 5] {
            for id in [0, 7, u32::MAX] {
                assert_eq!(target(child_id(stage, id)), Target::Child { stage, id });
            }
            assert_eq!(target(stage as u64), Target::Stage(stage));
        }
    }
}
