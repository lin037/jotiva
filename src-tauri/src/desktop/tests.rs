use super::*;

#[test]
fn only_the_quick_panel_requesting_access_stays_visible() {
    let mut desktop = Desktop::default();
    desktop.accessibility_panels.insert(Some(7));
    assert!(!desktop.keeps_visible());
    desktop.accessibility_panels.insert(None);
    assert!(desktop.keeps_visible());
    desktop.accessibility_panels.remove(&None);
    assert!(!desktop.keeps_visible());
}

#[test]
fn remembered_origin_stays_on_the_smaller_destination_display() {
    let large = host::Rect {
        x: 0.0,
        y: 31.0,
        width: 3008.0,
        height: 1597.0,
    };
    let small = host::Rect {
        x: -1470.0,
        y: 1726.0,
        width: 1470.0,
        height: 922.0,
    };
    let mut point = LogicalPosition::new(2616.0, 654.0);
    move_to_screen(&mut point, large, small);
    assert!(point.x > small.x && point.x < 0.0 && point.y > small.y);
    move_to_screen(&mut point, small, large);
    assert!((point.x - 2616.0).abs() < 0.01 && (point.y - 654.0).abs() < 0.01);
}

#[test]
fn following_the_host_keeps_a_retracted_pinned_note_in_the_dock_until_restore() {
    let mut note = note_windows::NoteWindow::new(Some(4), LogicalPosition::new(0., 0.), true);
    note.pinned = true;
    note.visible = true;
    assert!(note.needs_visibility(Some(4), true));
    note.visible = false;
    assert!(!note.needs_visibility(Some(4), true));
    assert!(!note.needs_visibility(Some(5), true));
    assert!(note.needs_visibility(Some(4), false));
}

#[test]
fn switching_hosts_restores_the_explicit_shape_and_docking_is_reversible() {
    let mut desktop = Desktop::default();
    desktop.attachments.insert(
        4,
        Attachment {
            selected: Some(7),
            expanded: true,
            ..Attachment::default()
        },
    );
    let summary = Mode::Summary(7);
    assert!(desktop.restored_mode(summary, 4) == Mode::Edit(7));
    assert!(desktop.restored_mode(Mode::Hidden, 5) == Mode::Hidden);
    desktop.docked = true;
    assert!(desktop.restored_mode(summary, 4) == summary);
    desktop.docked = false;
    assert!(desktop.restored_mode(summary, 4) == Mode::Edit(7));
    desktop.attachments.get_mut(&4).unwrap().expanded = false;
    assert!(desktop.restored_mode(summary, 4) == summary);
}

#[test]
fn pin_only_keeps_the_selected_note_visible_across_app_switches() {
    let mut desktop = Desktop {
        mode: Mode::Edit(1),
        ..Desktop::default()
    };
    assert!(!desktop.keeps_visible());
    desktop.pinned = Some(1);
    assert!(desktop.keeps_visible() && desktop.floats_above());
    desktop.mode = Mode::Summary(1);
    assert!(desktop.keeps_visible());
    desktop.mode = Mode::Edit(2);
    assert!(!desktop.keeps_visible());
    desktop.pinned = None;
    desktop.standalone = Some(2);
    assert!(desktop.keeps_visible() && !desktop.floats_above());
}
