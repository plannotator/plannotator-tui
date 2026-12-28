//! Where the notes on the text go in the rail: each beside its text, or below the note before
//! it. Short of room below, they move up.

/// The fewest rows a bubble is drawn in: its borders and a line of text.
const LEAST_ROWS: u16 = 3;

/// Who keeps a place when the rail cannot hold every note, first to last.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Rank {
    /// Highlighted, and the newest note: one just saved is both.
    LitNewest,
    Lit,
    OnScreen,
    /// Its text starts just above the rows shown.
    Above,
}

/// A note that wants the rail.
#[derive(Debug, Clone, Copy)]
pub(super) struct Wanted {
    /// The screen row of its text.
    pub(super) row: u16,
    pub(super) height: u16,
    pub(super) rank: Rank,
}

/// The first row and the height of each of `notes`, in the rail's rows `top..bottom`; `None`
/// for one there is no room for.
///
/// A note starts at its text's row, or right below the note before it. Where that runs past
/// `bottom`, the last notes move up just enough to end there, and push those above them up
/// only as far as they must. When the notes are taller than the rail together, they get their
/// rows in the order of [`Rank`]. Only a highlighted note, or one taller than the whole rail,
/// is cut to the rows left.
pub(super) fn place(notes: &[Wanted], top: u16, bottom: u16) -> Vec<Option<(u16, u16)>> {
    let room = bottom.saturating_sub(top);
    let mut by_rank: Vec<(usize, &Wanted)> = notes.iter().enumerate().collect();
    by_rank.sort_by_key(|(_, note)| note.rank);
    let mut left = room;
    let mut kept: Vec<(usize, u16, u16)> = Vec::new();
    for (index, note) in by_rank {
        let cut = note.rank <= Rank::Lit || note.height > room;
        let height = if cut { note.height.min(left) } else { note.height };
        if height < LEAST_ROWS || height > left {
            continue;
        }
        left -= height;
        kept.push((index, note.row, height));
    }
    kept.sort_by_key(|&(index, ..)| index);

    let mut next = top;
    for (_, y, height) in &mut kept {
        *y = (*y).max(next);
        next = y.saturating_add(*height);
    }
    // The heights add up to the room at most, so this never reaches above `top`.
    let mut end = bottom;
    let mut places = vec![None; notes.len()];
    for &(index, y, height) in kept.iter().rev() {
        let y = y.min(end.saturating_sub(height));
        end = y;
        if let Some(place) = places.get_mut(index) {
            *place = Some((y, height));
        }
    }
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(row: u16, height: u16) -> Wanted {
        Wanted { row, height, rank: Rank::OnScreen }
    }

    fn lit(row: u16, height: u16) -> Wanted {
        Wanted { rank: Rank::Lit, ..note(row, height) }
    }

    #[test]
    fn with_room_each_note_is_beside_its_text_or_below_the_one_before() {
        let notes = [note(2, 3), note(3, 4), note(15, 5)];
        assert_eq!(place(&notes, 1, 20), [Some((2, 3)), Some((5, 4)), Some((15, 5))]);
    }

    #[test]
    fn short_of_room_below_only_the_notes_in_the_way_move_up() {
        let notes = [note(2, 3), note(14, 3), note(18, 4), note(19, 3)];
        let moved = [Some((2, 3)), Some((10, 3)), Some((13, 4)), Some((17, 3))];
        assert_eq!(place(&notes, 1, 20), moved);
        assert_eq!(place(&notes[1..], 10, 20), moved[1..], "exactly full, and never above the top");
    }

    #[test]
    fn a_rail_too_short_for_all_keeps_the_highlighted_one_and_the_order() {
        let notes = [note(1, 4), note(2, 4), lit(3, 4), note(4, 3)];
        assert_eq!(place(&notes, 0, 9), [Some((1, 4)), None, Some((5, 4)), None]);
        let saved = Wanted { rank: Rank::LitNewest, ..note(3, 4) };
        assert_eq!(place(&[lit(3, 5), saved], 0, 8), [Some((0, 4)), Some((4, 4))]);
        let above = Wanted { rank: Rank::Above, ..note(0, 4) };
        assert_eq!(place(&[above, note(3, 4)], 0, 6), [None, Some((2, 4))]);
    }

    #[test]
    fn a_note_taller_than_the_rail_is_cut_to_it() {
        assert_eq!(place(&[note(8, 30)], 2, 12), [Some((2, 10))]);
        assert_eq!(place(&[lit(8, 30), note(9, 3)], 2, 12), [Some((2, 10)), None]);
        assert_eq!(place(&[lit(0, 3)], 5, 7), [None], "no room for a bubble at all");
    }
}
