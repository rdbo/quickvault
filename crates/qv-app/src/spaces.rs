// SPDX-License-Identifier: AGPL-3.0-or-later

//! The app's spaces (0016 §1–2): which space a screen belongs to, and
//! switching to a space's home.
use crate::controller::{Controller, FormEpoch};
use crate::workspace::Screen;
pub use qv_core::Space;

/// The space a screen belongs to; `None` for the vault-wide pages
/// (generator, sync, trash, conflicts, snapshots, archives, settings), which
/// keep the space the user came from.
pub fn of(screen: &Screen) -> Option<Space> {
    match screen {
        Screen::Tasks | Screen::TaskEdit => Some(Space::Tasks),
        Screen::Boards | Screen::Board(_) => Some(Space::Canvas),
        Screen::Files(_) => Some(Space::Files),
        Screen::Notes | Screen::Note(_) => Some(Space::Notes),
        s if s.is_list() || s.is_vault_detail() => Some(Space::Vault),
        _ => None,
    }
}

impl Controller {
    /// Go to a space's home: the Vault list shown last, the task board, the
    /// board list, the Files folder shown last or the note list. Refused while a form holds
    /// input (it would be lost).
    pub fn switch_space(&self, epoch: FormEpoch, space: Space) {
        let Some(to) = self
            .peek(epoch, |ws| {
                (!ws.screen.is_form()).then(|| match space {
                    Space::Vault => ws.list_context(),
                    Space::Tasks => Screen::Tasks,
                    Space::Canvas => Screen::Boards,
                    Space::Files => Screen::Files(ws.files_home),
                    Space::Notes => Screen::Notes,
                })
            })
            .flatten()
        else {
            return;
        };
        self.navigate(epoch, to);
    }
}
