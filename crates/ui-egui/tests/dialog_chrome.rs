//! Dialog cards keep their padding, and text fields are tall enough to use.

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_ui_egui::PdfCraftApp;

// The upstream hosted Dialog uses Pad::Regular (12 logical pixels).
const DIALOG_INSET: f32 = 12.0;

fn app(ctx: &egui::Context) -> PdfCraftApp {
    let spec = craft::ui::InstallSpec::new(craft::host::target::ShellInfo::default(), std::sync::Arc::new(craft::window::system::NoWindows));
    craft::ui::shell::embed::install(ctx, spec, &pdfcraft_ui_egui::fonts::ui_fonts(pdfcraft_ui_egui::i18n::Lang::EN)).unwrap();
    PdfCraftApp::new(ctx)
}

fn fixture() -> Vec<u8> {
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 200 300] >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 300] >>",
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    out
}

fn card(h: &Harness<'_, PdfCraftApp>, id: &str) -> egui::Rect {
    h.get_by_role_and_label(Role::Dialog, id).rect()
}

fn protected() -> Vec<u8> {
    let mut doc = pdfcraft_cos::Document::open(std::sync::Arc::new(fixture())).unwrap();
    doc.set_encryption(&pdfcraft_cos::NewEncryption {
        algorithm: pdfcraft_cos::Algorithm::Aes256,
        user_password: "pw",
        owner_password: "owner",
        permissions: -1,
        encrypt_metadata: true,
        seed: [4; 32],
    })
    .unwrap();
    pdfcraft_cos::write_full(&doc, &Default::default()).unwrap()
}

#[test]
fn document_properties_fields_are_tall_and_inset() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        let mut app = app(&cc.egui_ctx);
        app.set_option(&cc.egui_ctx, "language", "en").unwrap();
        app.open_bytes(&cc.egui_ctx, "doc.pdf", None, fixture()).unwrap();
        app.set_option(&cc.egui_ctx, "dialog", "properties").unwrap();
        app
    });
    h.run_steps(4);
    let card = card(&h, "Document Properties");
    let heading = h.get_by_role_and_label(Role::Heading, "Document Properties").rect();
    assert!(heading.left() - card.left() >= DIALOG_INSET, "heading inset {heading:?} in {card:?}");
    assert!(heading.top() - card.top() >= DIALOG_INSET, "heading inset {heading:?} in {card:?}");
    let field = h.get_by_role_and_label(Role::TextInput, "Title").rect();
    assert!(field.height() >= 30.0, "title field {field:?}");
    assert!(field.left() >= card.left() + DIALOG_INSET, "title field {field:?} in {card:?}");
    assert!(field.right() <= card.right() - DIALOG_INSET, "title field {field:?} in {card:?}");
}

#[test]
fn password_prompt_field_is_tall_and_inset() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        let mut app = app(&cc.egui_ctx);
        app.set_option(&cc.egui_ctx, "language", "en").unwrap();
        app.open_bytes(&cc.egui_ctx, "secret.pdf", None, protected()).unwrap();
        app
    });
    h.run_steps(4);
    let card = card(&h, "Password required");
    let field = h.get_by_role_and_label(Role::PasswordInput, "Password").rect();
    assert!(field.height() >= 30.0, "password field {field:?}");
    assert!(field.left() - card.left() >= DIALOG_INSET, "password field {field:?} in {card:?}");
    assert!(card.right() - field.right() >= DIALOG_INSET, "password field {field:?} in {card:?}");
    let heading = h.get_by_role_and_label(Role::Heading, "Password required").rect();
    assert!(heading.top() - card.top() >= DIALOG_INSET, "heading inset {heading:?} in {card:?}");
}

#[test]
fn document_properties_long_filename_does_not_overflow_card() {
    let long_name = "Global_sociology_introducing_five_contemporary_societies_Schneider_Linda_Silverman_Arnold_2000_Boston_isbn13_9780072294309_hash_3d2960a9212a8573bba2536e91f36e59_archive_copy.pdf";
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(move |cc| {
        let mut app = app(&cc.egui_ctx);
        app.set_option(&cc.egui_ctx, "language", "en").unwrap();
        app.open_bytes(&cc.egui_ctx, long_name, None, fixture()).unwrap();
        app.set_option(&cc.egui_ctx, "dialog", "properties").unwrap();
        app
    });
    h.run_steps(4);
    let card = card(&h, "Document Properties");
    assert!(card.width() <= 700.0, "dialog card should not blow out horizontally on long filename, width was: {}", card.width());
}

#[test]
fn watermark_dialog_stays_content_sized_across_frames() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        let mut app = app(&cc.egui_ctx);
        app.set_option(&cc.egui_ctx, "language", "en").unwrap();
        app.open_bytes(&cc.egui_ctx, "watermark.pdf", None, fixture()).unwrap();
        app.set_option(&cc.egui_ctx, "dialog", "watermark").unwrap();
        app
    });

    // Allow egui's first-frame font setup to settle, then exercise the live modal
    // repeatedly. A full-height separator used to make the modal re-center and
    // move its controls out of view on subsequent frames.
    h.run_steps(4);

    // Every watermark input must have a programmatic name, including the numeric
    // editor paired with each slider and the shared page-range controls.
    let dialog = h.get_by_role_and_label(Role::Dialog, "Add Watermark");
    dialog.get_by_role_and_label(Role::MultilineTextInput, "Text");
    for label in ["Font", "Rotation", "Opacity", "横向间距", "纵向间距", "自定义页码"] {
        assert!(dialog.query_all_by_label(label).next().is_some(), "watermark control must be named: {label}");
    }

    // Tiling is the default. Turning it off replaces the spacing inputs with the position selector.
    dialog.get_by_role_and_label(Role::CheckBox, "平铺水印").click();
    h.run_steps(4);
    let dialog = h.get_by_role_and_label(Role::Dialog, "Add Watermark");
    assert!(dialog.query_all_by_label("水印位置").next().is_some(), "single watermark has a named position selector");
    assert!(dialog.query_all_by_label("横向间距").next().is_none(), "tile spacing is hidden for a single watermark");

    let mut previous_top: Option<f32> = None;
    for frame in 0..6 {
        h.run_steps(1);
        let modal = card(&h, "Add Watermark");
        assert!(modal.height() < 880.0, "frame {frame}: watermark modal unexpectedly tall: {modal:?}");
        assert!(modal.top() >= 0.0 && modal.bottom() <= 900.0, "frame {frame}: watermark modal is outside the viewport: {modal:?}");

        let cancel = h.get_by_role_and_label(Role::Button, "Cancel").rect();
        assert!(
            cancel.top() >= modal.top() && cancel.bottom() <= modal.bottom(),
            "frame {frame}: Cancel is outside the modal: {cancel:?} in {modal:?}"
        );
        assert!(cancel.top() >= 0.0 && cancel.bottom() <= 900.0, "frame {frame}: Cancel moved outside the viewport: {cancel:?}");
        if let Some(top) = previous_top {
            assert!((modal.top() - top).abs() < 2.0, "frame {frame}: modal jumped vertically: {modal:?}, previous top {top}");
        }
        previous_top = Some(modal.top());
    }
}

#[test]
fn page_and_zoom_fields_are_in_the_top_toolbar() {
    let mut h = Harness::builder().with_size(egui::vec2(1400.0, 900.0)).build_eframe(|cc| {
        let mut app = app(&cc.egui_ctx);
        app.set_option(&cc.egui_ctx, "language", "en").unwrap();
        app.open_bytes(&cc.egui_ctx, "toolbar.pdf", None, fixture()).unwrap();
        app
    });
    h.run_steps(5);

    let page = h.get_by_role_and_label(Role::TextInput, "Current page").rect();
    let zoom = h.get_by_role_and_label(Role::SpinButton, "Zoom").rect();
    let body_top = h.state().views[0].viewport_rect().top();
    for (name, field) in [("page", page), ("zoom", zoom)] {
        assert!(field.top() >= 0.0 && field.bottom() <= body_top + 1.0, "{name} field belongs above the document: {field:?}");
    }
    assert!((page.center().y - zoom.center().y).abs() < 3.0, "page and zoom fields should share one toolbar row: {page:?}, {zoom:?}");
    assert!(page.left() < zoom.left(), "page controls should precede zoom controls: {page:?}, {zoom:?}");
}

#[test]
fn watermark_dialog_remains_within_a_narrow_window() {
    let mut h = Harness::builder().with_size(egui::vec2(520.0, 620.0)).build_eframe(|cc| {
        let mut app = app(&cc.egui_ctx);
        app.set_option(&cc.egui_ctx, "language", "en").unwrap();
        app.open_bytes(&cc.egui_ctx, "watermark.pdf", None, fixture()).unwrap();
        app.set_option(&cc.egui_ctx, "dialog", "watermark").unwrap();
        app
    });
    h.run_steps(8);
    let modal = card(&h, "Add Watermark");
    assert!(modal.left() >= 0.0 && modal.right() <= 520.0, "dialog stays in the narrow window: {modal:?}");
    let cancel = h.get_by_role_and_label(Role::Button, "Cancel").rect();
    assert!(cancel.bottom() <= 620.0, "Cancel remains reachable: {cancel:?}");
}
