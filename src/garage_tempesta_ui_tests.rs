//! Rendered Add and Replace coverage for the two complete Tempesta loadouts.
use super::*;

fn author_tempesta(ui: &mut Ui, save: &mut Save, draw: &mut Draw<'_>, case: &Case, expected: &Recipe) {
    let police = case.title == "Police Tempesta";
    assert!(ui.button(save, draw, "Native emergency").is_none());
    ui.paste(
        save,
        draw,
        |label| label.starts_with("Find a vehicle"),
        "Valiant".into(),
    );
    assert!(
        ui.button(save, draw, "Choose a native police configuration")
            .is_none()
    );
    assert!(ui.button(save, draw, "Valiant Tempesta").is_none());
    assert!(ui.button(save, draw, "Edit as local draft").is_none());
    ui.assert_visible(save, draw, "Ordered parts · 126");
    ui.assert_visible(save, draw, "Fitted equipment · 5");

    if police {
        ui.paste_last(
            save,
            draw,
            |label| label == "Valiant Tempesta",
            case.title.into(),
        );
        assert!(ui.button(save, draw, "Ordered parts · 126").is_none());
        assert!(ui.button(save, draw, "Select all").is_none());
        let ordered = expected
            .parts
            .iter()
            .map(|word| format!("{word:08X}"))
            .collect::<Vec<_>>()
            .join(" ");
        ui.paste(
            save,
            draw,
            |label| label == "Hexadecimal part IDs in order",
            ordered,
        );
        assert!(ui.button(save, draw, "Replace range").is_none());
        ui.assert_visible(save, draw, "Ordered parts · 127");
        assert!(ui.button(save, draw, "Ordered parts · 127").is_none());
    } else {
        assert!(expected.parts.contains(&0x3769_1CAD));
        assert!(!expected.parts.contains(&0x129D_05AF));
        assert!(expected.children.iter().any(|&(item, _)| item == 0x3616_7500));
    }

    assert!(ui.button(save, draw, "Fitted equipment · 5").is_none());
    assert!(ui.button(save, draw, "Clear fitted equipment").is_none());
    ui.assert_visible(save, draw, "Fitted equipment · 0");
    assert!(ui.button(save, draw, "Show experimental equipment").is_none());
    assert_eq!(expected.children.len(), 26);
    assert!(expected.equipped.is_empty());
    let mut query = String::from("Find fitted equipment by name, mount, or ID");
    let mut next_offset = 1;
    let mut skipped = Vec::new();
    for (position, &(item, _)) in expected.children.iter().enumerate() {
        let offset = expected.child_offset(position);
        while next_offset < offset {
            assert!(ui.button(save, draw, "Skip offset").is_none());
            skipped.push(next_offset);
            next_offset += 1;
        }
        assert_eq!(next_offset, offset);
        let item_id = format!("{item:08X}");
        ui.paste(save, draw, |label| label == query, item_id.clone());
        assert!(
            ui.click(save, draw, |label| label.starts_with("Fit ") && label.contains(&item_id))
                .is_none()
        );
        ui.assert_visible(save, draw, &format!("Fitted equipment · {}", position + 1));
        query = item_id;
        next_offset = offset + 1;
    }
    assert_eq!(skipped, if police { vec![16] } else { vec![] });
    assert!(ui.button(save, draw, "Fitted equipment · 26").is_none());
    assert!(ui.button(save, draw, "Review custom build").is_none());
    ui.assert_visible(
        save,
        draw,
        &format!("Review {} experimental choices", case.review_count),
    );
    ui.assert_visible(
        save,
        draw,
        &format!("{} · {} parts · 26 attachments", case.title, expected.parts.len()),
    );
    assert!(
        ui.button(save, draw, "I confirm the experimental selections in this draft")
            .is_none()
    );
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn blank_settings_police_tempesta_authors_exact_add_and_replace_through_garage() {
    check_authored(
        Case {
            title: "Police Tempesta",
            source_title: "Valiant Tempesta",
            review_count: 29,
            livery_suffix: None,
        },
        author_tempesta,
    );
}

#[cfg(feature = "private-comparison-tests")]
#[test]
fn blank_settings_valiant_tempesta_authors_exact_add_and_replace_through_garage() {
    check_authored(
        Case {
            title: "Valiant Tempesta",
            source_title: "Valiant Tempesta",
            review_count: 24,
            livery_suffix: None,
        },
        author_tempesta,
    );
}
