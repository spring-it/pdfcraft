use pdfcraft_fonts::shaped_text::{is_thai, thai_refusal, thai_width};

use super::marks::{
    Background, Context, HeaderFooter, MarkKind, MarkText, Watermark, add_picture_resource, bates_start, expand, header_font_runs, matrix_number, n,
    picture, picture_at, rgb, shrink_matrix,
};
use super::place::{
    END, Isolation, add_page_resources, add_resources, begin, check, check_on_top, contents, free_font_name, isolation, page_fonts, page_list, place,
    place_inside_wrapper, stream_tag, undrawable, wrapper_role,
};
use super::{Document, EditError, Object, added, backdrop, helvetica_width};

/// Commit one complete mark operation only after every selected page succeeds. The snapshot
/// shares original bytes, cross-references, caches and unchanged objects; only the overlay table
/// and document metadata are copied. Dropping a failed stage also drops removed marks, changed
/// page/resources/backdrop dictionaries and new objects, including the allocation cursor.
fn apply_mark_transaction(doc: &mut Document, apply: impl FnOnce(&mut Document) -> Result<(), EditError>) -> Result<(), EditError> {
    let mut staged = doc.clone();
    apply(&mut staged)?;
    *doc = staged;
    Ok(())
}

/// Add a header and footer to `pages` (0-based). With `replace`, existing headers and footers on
/// those pages are removed first (Acrobat's Replace Existing). The whole call is atomic:
/// on error, the document (including earlier selected pages) is unchanged.
pub fn add_header_footer(doc: &mut Document, pages: &[usize], hf: &HeaderFooter, replace: bool, cx: &Context) -> Result<(), EditError> {
    apply_mark_transaction(doc, |staged| add_header_footer_in_place(staged, pages, hf, replace, cx))
}

fn add_header_footer_in_place(doc: &mut Document, pages: &[usize], hf: &HeaderFooter, replace: bool, cx: &Context) -> Result<(), EditError> {
    let all = page_list(doc);
    check(pages, all.len())?;
    if hf.text.iter().all(|t| t.trim().is_empty()) {
        return Err(EditError::Invalid("type the header or footer text first".into()));
    }
    if hf.local_face.is_none()
        && let Some(why) = hf.text.iter().find_map(|t| thai_refusal(t))
    {
        return Err(EditError::Invalid(why));
    }
    if let Some(c) = hf.first_undrawable() {
        return Err(undrawable(c));
    }
    if !(hf.font_size.is_finite() && hf.font_size > 0.0 && hf.font_size <= 200.0 && hf.margins.iter().all(|m| m.is_finite() && *m >= 0.0)) {
        return Err(EditError::Invalid("invalid font size or margins".into()));
    }
    // Page numbers count up from start_number, so the last selected page needs the most room.
    // Refuse the whole run before drawing anything: headers applied to some pages and then a
    // failed page number would leave the document half changed.
    let last_number = u64::from(hf.start_number)
        .checked_add(pages.len().saturating_sub(1) as u64)
        .ok_or_else(|| EditError::Invalid("the header page numbers are too large".into()))?;
    if last_number > u64::from(u32::MAX) {
        return Err(EditError::Invalid(format!(
            "the header start number {} leaves no room for {} pages (page numbers stop at {})",
            hf.start_number,
            pages.len(),
            u32::MAX
        )));
    }
    // The same goes for Bates numbers: the last selected page must still fit in a u64.
    let bates0 = hf.text.iter().find_map(|t| bates_start(t)).unwrap_or(1);
    if bates0.checked_add(pages.len().saturating_sub(1) as u64).is_none() {
        return Err(EditError::Invalid(format!(
            "the Bates start number {bates0} leaves no room for {} pages (Bates numbers stop at {})",
            pages.len(),
            u64::MAX
        )));
    }
    // Shrinking needs room on every page: refuse before anything is drawn or replaced.
    let shrinks = pages
        .iter()
        .map(|&i| hf.shrink.then(|| shrink_matrix(hf, all[i].display_size(doc), all[i].view_matrix(doc))).transpose())
        .collect::<Result<Vec<_>, _>>()?;
    for &i in pages {
        check_on_top(doc, &all[i])?;
    }
    if replace {
        remove_marks(doc, pages, MarkKind::HeaderFooter)?;
    }
    let all = page_list(doc);
    let count = all.len();
    let number_of = |k: usize| {
        u32::try_from(u64::from(hf.start_number) + k as u64).map_err(|_| EditError::Invalid("the header page numbers are too large".into()))
    };
    let bates_of = |k: usize| bates0.checked_add(k as u64).ok_or_else(|| EditError::Invalid("the Bates numbers are too large".into()));
    // Every Thai line drawn on any page (a Bates prefix may join a template's Thai), for its fonts.
    let mut fallback_lines = std::collections::BTreeSet::new();
    if hf.text.iter().any(|t| t.chars().any(|c| is_thai(c) || pdfcraft_fonts::cjk_document::is_cjk(c))) {
        for k in 0..pages.len() {
            let (number, bates) = (number_of(k)?, bates_of(k)?);
            for t in &hf.text {
                let expanded = expand(t, number, count, bates, cx);
                for line in expanded.lines() {
                    if let Some(face) = &hf.local_face {
                        fallback_lines.extend(
                            header_font_runs(face, line)
                                .into_iter()
                                .filter(|(covered, _)| !*covered)
                                .map(|(_, s)| s.to_owned()),
                        );
                    } else {
                        fallback_lines.insert(line.to_owned());
                    }
                }
            }
        }
    }
    let thai = MarkText::new(doc, &all, pages, fallback_lines.iter().map(String::as_str))?;
    for (k, &i) in pages.iter().enumerate() {
        let page = &all[i];
        let (w, h) = page.display_size(doc);
        let (number, bates) = (number_of(k)?, bates_of(k)?);
        let size = hf.font_size;
        let [top, bottom, left, right] = hf.margins;
        let slots: [Vec<String>; 6] = std::array::from_fn(|slot| {
            let template = &hf.text[slot];
            if template.trim().is_empty() { Vec::new() } else { expand(template, number, count, bates, cx).lines().map(str::to_owned).collect() }
        });
        let runs = hf.local_face.as_ref().map(|face| slots.iter().flatten().map(|line| header_font_runs(face, line)).collect::<Vec<_>>());
        let explicit = if let (Some(face), Some(runs)) = (&hf.local_face, &runs) {
            let rows = runs
                .iter()
                .flatten()
                .filter(|(covered, _)| *covered)
                .map(|(_, text)| face.layout(text).map_err(EditError::Invalid))
                .collect::<Result<Vec<_>, _>>()?;
            if rows.is_empty() {
                None
            } else {
                let mut fonts = page_fonts(doc, page);
                let (resource, encoded) = face.embed_rows(doc, &mut fonts, &rows).map_err(EditError::Invalid)?;
                let mut own = super::Dict::new();
                if let Some(font) = fonts.get(resource.as_bytes()) {
                    own.set(resource.as_bytes().to_vec(), font.clone());
                }
                Some((resource, rows.into_iter().zip(encoded).collect::<Vec<_>>(), own))
            }
        } else {
            None
        };
        // The built-in resource remains available for a segment the selected face cannot draw.
        let preferred = match hf.font {
            added::Family::Helvetica => "PCHelv",
            added::Family::Times => "PCTimes",
            added::Family::Courier => "PCCour",
        };
        let base = hf.font.base_font(false, false);
        let resource = free_font_name(doc, &page_fonts(doc, page), preferred, base);
        let mut body: Vec<u8> = format!("BT\n/{resource} {} Tf\n{}\n", n(size), rgb(hf.color)).into_bytes();
        let mut lines_and_runs = runs.iter().flatten();
        let mut encoded = explicit.iter().flat_map(|(_, r, _)| r);
        let mut current = None;
        let mut underlines = String::new();
        for (slot, lines) in slots.iter().enumerate() {
            let header = slot < 3;
            let line_h = size * 1.2;
            for (li, line) in lines.iter().enumerate() {
                // Centred and right-aligned text is placed by its width in the chosen face.
                let face = |s: &str, size: f64| hf.font.width(s, size, false, false);
                let segments = lines_and_runs.next().map(|runs| {
                    runs.iter()
                        .map(|(covered, text)| {
                            let row = covered.then(|| encoded.next()).flatten();
                            let advance = row.map_or_else(|| thai_width(text, size, face), |(r, _)| r.advance * size);
                            (*text, row, advance)
                        })
                        .collect::<Vec<_>>()
                });
                let tw = segments.as_ref().map_or_else(|| thai_width(line, size, face), |r| r.iter().map(|(_, _, w)| w).sum());
                let x = match slot % 3 {
                    0 => left,
                    1 => (w - tw) / 2.0,
                    _ => w - right - tw,
                };
                // Headers hang below the top margin; footers sit on the bottom margin.
                let y = if header { h - top - size * 0.8 - li as f64 * line_h } else { bottom + (lines.len() - 1 - li) as f64 * line_h };
                if let Some(segments) = segments {
                    let logical: String = line.encode_utf16().map(|u| format!("{u:04X}")).collect();
                    body.extend(format!("/Span <</ActualText <FEFF{logical}>>> BDC\n").bytes());
                    let mut pen = x;
                    for (text, row, advance) in segments {
                        if let Some(((row, codes), (chosen, ..))) = row.zip(explicit.as_ref()) {
                            body.extend(format!("/{chosen} {} Tf\n", n(size)).bytes());
                            for (glyph, code) in row.glyphs.iter().zip(codes) {
                                body.extend(
                                    format!("1 0 0 1 {} {} Tm <{code:04X}> Tj\n", n(pen + glyph.position[0] * size), n(y + glyph.position[1] * size))
                                        .bytes(),
                                );
                            }
                            body.extend(format!("/{resource} {} Tf\n", n(size)).bytes());
                            current = None;
                        } else {
                            thai.show(&mut body, text, pen, y, size, &resource, |s| face(s, size), &mut current);
                        }
                        pen += advance;
                    }
                    body.extend_from_slice(b"EMC\n");
                } else {
                    thai.show(&mut body, line, x, y, size, &resource, |s| face(s, size), &mut current);
                }
                if hf.underline {
                    underlines.push_str(&format!("{} {} {} {} re f\n", n(x), n(y - size * 0.15), n(tw), n((size * 0.06).max(0.4))));
                }
            }
        }
        body.extend_from_slice(b"ET\n");
        if !underlines.is_empty() {
            body.extend(format!("{}\n{underlines}", rgb(hf.color)).bytes());
        }
        let mut content = begin(MarkKind::HeaderFooter, "Header", page.view_matrix(doc)).into_bytes();
        content.extend(body);
        content.extend_from_slice(END.as_bytes());
        // A name already there is that very font (see `free_font_name`): left as it is.
        if let Some((_, _, fonts)) = explicit {
            super::place::add_page_fonts(doc, page, &fonts)?;
        }
        if !page_fonts(doc, page).contains(resource.as_bytes()) {
            add_page_resources(doc, page, None, &[(resource.into_bytes(), base)])?;
        }
        thai.add_to(doc, &page_list(doc)[i])?;
        let page = &page_list(doc)[i];
        place(doc, page, MarkKind::HeaderFooter, content, false)?;
        if let Some(Some(m)) = shrinks.get(k) {
            let cm = format!("{} cm\n", m.map(matrix_number).join(" "));
            let page = &page_list(doc)[i];
            place_inside_wrapper(doc, page, MarkKind::HeaderFooter.tag(), cm.into_bytes())?;
        }
    }
    Ok(())
}

/// Add a text or picture watermark to `pages`. All selected pages, including mark replacement,
/// form one transaction; on error, the document is unchanged.
pub fn add_watermark(doc: &mut Document, pages: &[usize], wm: &Watermark, replace: bool) -> Result<(), EditError> {
    apply_mark_transaction(doc, |staged| add_watermark_in_place(staged, pages, wm, replace))
}

fn add_watermark_in_place(doc: &mut Document, pages: &[usize], wm: &Watermark, replace: bool) -> Result<(), EditError> {
    let all = page_list(doc);
    check(pages, all.len())?;
    let text = wm.text.trim();
    if text.is_empty() && wm.source.is_none() {
        return Err(EditError::Invalid("type the watermark text first".into()));
    }
    if let Some(why) = wm.source.is_none().then(|| thai_refusal(text)).flatten() {
        return Err(EditError::Invalid(why));
    }
    if let Some(c) = wm.first_undrawable() {
        return Err(undrawable(c));
    }
    if !(wm.opacity.is_finite()
        && wm.rotation.is_finite()
        && wm.font_size.is_finite()
        && wm.font_size >= 0.0
        && wm.scale.is_finite()
        && wm.raster_dpi.is_finite()
        && wm.raster_dpi >= 0.0
        && wm.tile_gap.iter().all(|gap| gap.is_finite())
        && wm.offset.iter().all(|o| o.is_finite()))
    {
        return Err(EditError::Invalid("invalid watermark settings".into()));
    }
    if !wm.behind {
        for &i in pages {
            check_on_top(doc, &all[i])?;
        }
    }
    if replace {
        remove_marks(doc, pages, MarkKind::Watermark)?;
    }
    let opacity = wm.opacity.clamp(0.0, 1.0);
    let lines: Vec<&str> = text.lines().collect();
    let thai = if wm.source.is_none() { MarkText::new(doc, &page_list(doc), pages, lines.iter().copied())? } else { MarkText::default() };
    for &i in pages {
        let page = page_list(doc)[i].clone();
        let (w, h) = page.display_size(doc);
        if let Some(src) = &wm.source {
            let mut content = begin(MarkKind::Watermark, "Watermark", page.view_matrix(doc));
            content.push_str(&format!("/PCGS{} gs\n", (opacity * 100.0).round() as i64));
            // Native file marks keep their fit-to-page scaling. Rasterized text carries its own
            // DPI and keeps the requested point size on every page.
            if wm.tile || wm.raster_dpi > 0.0 {
                let (dw, dh) = if wm.raster_dpi > 0.0 {
                    (src.size.0 / wm.raster_dpi, src.size.1 / wm.raster_dpi)
                } else {
                    let k = (w / src.size.0.max(0.01)).min(h / src.size.1.max(0.01)) * wm.scale.clamp(0.05, 1.0);
                    (src.size.0 * k, src.size.1 * k)
                };
                if !(dw.is_finite() && dh.is_finite() && dw > 0.0 && dh > 0.0) {
                    return Err(EditError::Invalid("invalid watermark image size".into()));
                }
                if wm.tile {
                    let step_x = (dw + wm.tile_gap[0].clamp(20.0, 260.0)).max(20.0);
                    let step_y = (dh + wm.tile_gap[1].clamp(20.0, 260.0)).max(20.0);
                    let mut draw_count = 0usize;
                    let mut row = 0usize;
                    let mut y = -dh;
                    while y <= h + dh && draw_count < 1200 {
                        let shift = if row.is_multiple_of(2) { 0.0 } else { step_x / 2.0 };
                        let mut x = -dw;
                        while x <= w + dw && draw_count < 1200 {
                            content.push_str(&picture_at(src, (dw, dh), wm.rotation, (x + shift + wm.offset[0], y + wm.offset[1])));
                            x += step_x;
                            draw_count += 1;
                        }
                        y += step_y;
                        row += 1;
                    }
                } else {
                    let col = usize::from(wm.position.min(8)) % 3;
                    let row = usize::from(wm.position.min(8)) / 3;
                    let xs = [34.0 + dw / 2.0, w / 2.0, w - 34.0 - dw / 2.0];
                    let ys = [h - 34.0 - dh / 2.0, h / 2.0, 34.0 + dh / 2.0];
                    content.push_str(&picture_at(src, (dw, dh), wm.rotation, (xs[col] + wm.offset[0], ys[row] + wm.offset[1])));
                }
            } else {
                content.push_str(&picture(src, (w, h), wm.scale, wm.rotation, wm.offset));
            }
            content.push_str(END);
            add_resources(doc, &page, Some(opacity), None)?;
            add_picture_resource(doc, &page_list(doc)[i].clone(), src)?;
            let page = &page_list(doc)[i];
            place(doc, page, MarkKind::Watermark, content.into_bytes(), wm.behind)?;
            continue;
        }
        let widest = lines.iter().map(|l| thai_width(l, 1.0, helvetica_width)).fold(0.0, f64::max).max(0.01);
        let size = if wm.font_size > 0.0 { wm.font_size } else { ((w * w + h * h).sqrt() * 0.5 / widest).clamp(6.0, 300.0) };
        let (s, c) = wm.rotation.to_radians().sin_cos();
        let (cx, cy) = (w / 2.0 + wm.offset[0], h / 2.0 + wm.offset[1]);
        let mut content = begin(MarkKind::Watermark, "Watermark", page.view_matrix(doc)).into_bytes();
        content.extend(
            format!(
                "/PCGS{} gs\n{} {} {} {} {} {} cm\nBT\n/PCHelv {} Tf\n{}\n",
                (opacity * 100.0).round() as i64,
                n(c),
                n(s),
                n(-s),
                n(c),
                n(cx),
                n(cy),
                n(size),
                rgb(wm.color)
            )
            .bytes(),
        );
        let line_h = size * 1.15;
        let total = line_h * (lines.len() as f64 - 1.0);
        let mut current = None;
        for (li, line) in lines.iter().enumerate() {
            let tw = thai_width(line, size, helvetica_width);
            thai.show(
                &mut content,
                line,
                -tw / 2.0,
                total / 2.0 - li as f64 * line_h - size * 0.35,
                size,
                "PCHelv",
                |s| helvetica_width(s, size),
                &mut current,
            );
        }
        content.extend_from_slice(b"ET\n");
        content.extend_from_slice(END.as_bytes());
        add_resources(doc, &page, Some(opacity), None)?;
        thai.add_to(doc, &page_list(doc)[i])?;
        let page = &page_list(doc)[i];
        place(doc, page, MarkKind::Watermark, content, wm.behind)?;
    }
    Ok(())
}

/// Add a solid-colour background behind the content of `pages`. With `bg.replace_backdrop`, a
/// white backdrop a page paints itself is replaced first, so the background shows (see
/// [`backdrop`]); a picture backdrop (a scan) still hides it. All selected pages, including
/// replacement and backdrop edits, form one transaction; on error, the document is unchanged.
pub fn add_background(doc: &mut Document, pages: &[usize], bg: &Background, replace: bool) -> Result<(), EditError> {
    apply_mark_transaction(doc, |staged| add_background_in_place(staged, pages, bg, replace))
}

fn add_background_in_place(doc: &mut Document, pages: &[usize], bg: &Background, replace: bool) -> Result<(), EditError> {
    let all = page_list(doc);
    check(pages, all.len())?;
    if replace {
        remove_marks(doc, pages, MarkKind::Background)?;
    }
    let opacity = if bg.opacity.is_finite() { bg.opacity.clamp(0.0, 1.0) } else { 1.0 };
    for &i in pages {
        let mut page = page_list(doc)[i].clone();
        if bg.replace_backdrop && backdrop::replace(doc, &page)? {
            page = page_list(doc)[i].clone();
        }
        let (w, h) = page.display_size(doc);
        let mut content = begin(MarkKind::Background, "Background", page.view_matrix(doc));
        match &bg.source {
            Some(src) => {
                content.push_str(&format!("/PCGS{} gs\n", (opacity * 100.0).round() as i64));
                content.push_str(&picture(src, (w, h), bg.scale, 0.0, [0.0; 2]));
            }
            None => content.push_str(&format!("/PCGS{} gs\n{}\n0 0 {} {} re f\n", (opacity * 100.0).round() as i64, rgb(bg.color), n(w), n(h))),
        }
        content.push_str(END);
        add_resources(doc, &page, Some(opacity), None)?;
        if let Some(src) = &bg.source {
            add_picture_resource(doc, &page_list(doc)[i].clone(), src)?;
        }
        let page = &page_list(doc)[i];
        place(doc, page, MarkKind::Background, content.into_bytes(), true)?;
    }
    Ok(())
}

/// Remove marks of `kind` from `pages`; returns how many were removed. Wrappers left with
/// nothing after them go too, restoring the original content list; a wrapper that content
/// after it still relies on (another tool's appended stream) stays. Removing backgrounds also
/// turns a backdrop [`add_background`] replaced back on where that is still safe; the pages where
/// it isn't are [`backdrops_left_off`].
pub fn remove_marks(doc: &mut Document, pages: &[usize], kind: MarkKind) -> Result<usize, EditError> {
    let all = page_list(doc);
    check(pages, all.len())?;
    let mut removed = 0;
    for &i in pages {
        let page = &all[i];
        if kind == MarkKind::Background {
            backdrop::restore(doc, page)?;
        }
        let list = contents(doc, page)?;
        let before = list.len();
        let mut kept: Vec<Object> = list.into_iter().filter(|o| stream_tag(doc, o).as_deref() != Some(kind.tag())).collect();
        removed += before - kept.len();
        // Strip only wrapper pairs whose close ends the list (after stripping the pairs after
        // it): nothing comes after them to need the state they restore. Pairs come from the
        // operators; for content that can't be read that precisely, from the wrapper streams
        // alone, so updating a mark there doesn't nest another wrapper each time.
        if before != kept.len() {
            let wrappers = match isolation(doc, &kept) {
                Isolation::Clean { wrappers, .. } => wrappers,
                Isolation::Unknown { .. } | Isolation::TooDeep => {
                    let mut opens = Vec::new();
                    let mut pairs = Vec::new();
                    for (i, o) in kept.iter().enumerate() {
                        match wrapper_role(doc, o) {
                            Some(true) => opens.push(i),
                            Some(false) => pairs.extend(opens.pop().map(|open| (open, i))),
                            None => {}
                        }
                    }
                    pairs
                }
            };
            let pairs: std::collections::HashMap<usize, usize> = wrappers.into_iter().map(|(open, close)| (close, open)).collect();
            let mut discarded = std::collections::HashSet::new();
            let mut end = kept.len();
            while let Some(close) = end.checked_sub(1) {
                if discarded.contains(&close) {
                    end = close;
                } else if let Some(&open) = pairs.get(&close) {
                    discarded.insert(open);
                    discarded.insert(close);
                    end = close;
                } else {
                    break;
                }
            }
            kept = kept.into_iter().enumerate().filter(|(i, _)| !discarded.contains(i)).map(|(_, o)| o).collect();
        }
        if before != kept.len() {
            doc.update_dict(page.obj, |d| d.set(b"Contents".to_vec(), Object::Array(kept)))?;
        }
    }
    Ok(removed)
}

/// Which kinds of marks the document has (for enabling Update/Remove).
pub fn marks_present(doc: &Document) -> Vec<MarkKind> {
    added::scan_markers(doc).marks
}
