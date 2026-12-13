//! Optional, independent A/B tests for salon selections left in a dual swap.
use super::*;
use crate::appearance::barber;

const STYLE: u32 = 0x68146fbf;
const DYE: u32 = 0xc428c925;
const BEARD: u32 = 0x1eeeb258;
const BEARD_DYE: u32 = 0x104ddb0a;
const INVENTORY: u32 = 0xd3f59a5e;
const BLONDE: u32 = 0x18661102;

#[derive(Debug, PartialEq, Clone, Copy)]
pub(super) enum Trial {
    MandyDye,
    KodakBeard,
}

impl Trial {
    pub(super) fn available(save: &Save, look: &Look) -> Option<Self> {
        let item = |slot| barber::current_item(save, look.owner, slot);
        if item(STYLE).ok()?.is_some() {
            return None;
        }
        match (look.owner, look.head) {
            (Body::Lucia, 0xda41b1ae)
                if item(DYE).ok()? == Some(0xafa8b4c2)
                    && look.fields[&BASE_LOOK].1.contains("0x18661102") =>
            {
                Some(Self::MandyDye)
            }
            (Body::Jason, presets::KB)
                if look.name == "Kodak Black" && item(BEARD).ok()? == Some(0xaa57d686) =>
            {
                Some(Self::KodakBeard)
            }
            _ => None,
        }
    }

    fn stage(self, save: &mut Save, expected: &Look) -> Result<(), String> {
        if inspect(save, expected.owner)? != *expected
            || Self::available(save, expected) != Some(self)
        {
            return Err("The look or salon selection changed. Reopen the preset.".into());
        }
        let mut draft = save.clone();
        let (slot, target) = match self {
            Self::MandyDye => {
                if !presets::validate_import(save, expected)? {
                    return Err("Start with the Mandy preset.".into());
                }
                barber::update_item(&mut draft, Body::Lucia, DYE, BLONDE)?;
                (DYE, Some(BLONDE))
            }
            Self::KodakBeard => {
                barber::remove_shaped_stubble(&mut draft)?;
                (BEARD, None)
            }
        };
        if save
            .section_bodies()
            .any(|(k, data)| k != INVENTORY && draft.section_bytes(k) != Some(data))
        {
            return Err("Unexpected change outside inventory.".into());
        }
        for body in [Body::Lucia, Body::Jason] {
            for key in [STYLE, DYE, BEARD, BEARD_DYE] {
                let wanted = if body == expected.owner && key == slot {
                    target
                } else {
                    barber::current_item(save, body, key)?
                };
                if barber::current_item(&draft, body, key)? != wanted {
                    return Err("Salon verification failed. No changes applied.".into());
                }
            }
        }
        *save = draft;
        Ok(())
    }

    pub(super) fn show(
        self,
        ui: &mut egui::Ui,
        save: &mut Save,
        look: &Look,
        msg: &mut String,
    ) -> bool {
        let (description, action) = match self {
            Self::MandyDye => (
                "Mandy uses Light Blonde. Lucia’s salon still has Intense Dark Brown selected.",
                "Match salon dye to Mandy",
            ),
            Self::KodakBeard => (
                "Jason still has Shaped Stubble selected. This removes that salon purchase from the draft and keeps the beard color.",
                "Remove Shaped Stubble",
            ),
        };
        ui.label(description);
        ui.weak("Optional test on a spare copy. Face data stays unchanged. Undo restores the salon selection.");
        if ui.button(action).clicked() {
            match self.stage(save, look) {
                Ok(()) => {
                    *msg = "Salon test applied to the draft.".into();
                    return true;
                }
                Err(e) => *msg = e,
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {


}
