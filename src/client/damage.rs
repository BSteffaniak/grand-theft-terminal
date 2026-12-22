//! Changing a few distant half blocks can make an ordinary row diff resend
//! every intervening truecolor style. Keep full scene evaluation, but submit
//! only changed runs to the terminal's in-place encoder.
use bmux_tui::{
    damage::Damage,
    paint::PaintCx,
    terminal::{DrawStats, Terminal},
};
use std::{
    io::{self, Write},
    ops::Range,
};

#[derive(Default)]
pub(super) struct Runs(Vec<(u16, Range<u16>)>);

impl Runs {
    pub(super) fn draw(
        &mut self,
        terminal: &mut Terminal<impl Write>,
        paint: impl FnOnce(&mut PaintCx<'_, '_>),
    ) -> io::Result<DrawStats> {
        if terminal.retained_buffer().is_none() {
            return terminal.draw(paint);
        }
        let prepared = terminal.prepare_frame(Damage::Full, paint);
        self.commit(terminal, prepared)
    }

    pub(super) fn commit(
        &mut self,
        terminal: &mut Terminal<impl Write>,
        prepared: Option<bmux_tui::presentation::PreparedPresentation>,
    ) -> io::Result<DrawStats> {
        // GTT handles input outside the terminal's hit map. Only use the cell
        // path for plain frames, leaving richer output to the normal commit.
        if let (Some(frame), Some(old)) = (&prepared, terminal.retained_buffer())
            && terminal.cursor().is_none()
            && frame.cursor().is_none()
            && frame.hits().regions().is_empty()
            && terminal.hits().regions().is_empty()
            && frame.grid_fragments().is_empty()
            && frame.native_pictures().is_empty()
            && frame.occluded_regions().is_empty()
            && frame.image_scene().source_placements().len() == 0
            && terminal.image_scene().source_placements().len() == 0
            && frame.images().is_empty()
            && frame.links().is_empty()
            && terminal.images().is_empty()
            && terminal.retained_links().is_empty()
            && old.area() == frame.buffer().area()
            && old.area().width != 0
        {
            let new = frame.buffer();
            let width = usize::from(old.area().width);
            self.0.clear();
            for (y, (a, b)) in old
                .cells()
                .chunks_exact(width)
                .zip(new.cells().chunks_exact(width))
                .enumerate()
            {
                if a == b {
                    continue;
                }
                // Compare resolved cells, not indices into unrelated style tables.
                let mut start = None;
                for (x, (left, right)) in a.iter().zip(b).enumerate() {
                    if left != right {
                        start.get_or_insert(x as u16);
                    } else if let Some(x0) = start.take() {
                        self.0.push((y as u16, x0..x as u16));
                    }
                }
                if let Some(x0) = start {
                    self.0.push((y as u16, x0..width as u16));
                }
            }
            // copy_cells expands both sides to whole graphemes. Keep the
            // synchronized frame boundary even for an unchanged delivery.
            return terminal.draw_over_with_output_hooks(
                |cx| {
                    for (y, columns) in &self.0 {
                        cx.copy_cells(new, *y, columns.clone());
                    }
                },
                |_, _| Ok(false),
                |_, _, _, _| Ok(()),
            );
        }
        terminal.draw_prepared_with_output_hooks(prepared, |_| Ok(false), |_, _, _| Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bmux_tui::{
        geometry::Rect,
        style::{Color, Style},
    };

    #[test]
    fn cursor_and_overlay_transitions_commit_metadata_even_without_cell_changes() {
        use bmux_tui::hit::HitRegion;
        let area = Rect::new(0, 0, 20, 3);
        let mut out = Terminal::new(Vec::new(), area);
        let mut runs = Runs::default();
        out.draw(|cx| cx.set_cursor_local(3, 1, true)).unwrap();
        out.writer_mut().clear();
        runs.draw(&mut out, |_| {}).unwrap();
        assert!(out.cursor().is_none());
        assert!(out.writer().windows(6).any(|w| w == b"\x1b[?25l"));
        runs.draw(&mut out, |cx| cx.push_hit(HitRegion::new("overlay", area)))
            .unwrap();
        assert_eq!(out.hits().regions().len(), 1);
        runs.draw(&mut out, |_| {}).unwrap();
        assert!(out.hits().regions().is_empty());
    }

    #[test]
    fn failed_sparse_flush_forces_a_full_retry() {
        #[derive(Default)]
        struct Writer(bool);
        impl Write for Writer {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                Ok(bytes.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                if self.0 {
                    return Err(io::ErrorKind::BrokenPipe.into());
                }
                Ok(())
            }
        }
        let mut out = Terminal::new(Writer::default(), Rect::new(0, 0, 20, 3));
        let mut runs = Runs::default();
        runs.draw(&mut out, |_| {}).unwrap();
        out.writer_mut().0 = true;
        let paint = |cx: &mut PaintCx<'_, '_>| cx.replace_cell(7, 1, "▀", Style::new());
        assert_eq!(
            runs.draw(&mut out, paint).unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
        assert!(out.retained_buffer().is_none());
        out.writer_mut().0 = false;
        assert!(runs.draw(&mut out, paint).unwrap().full_repaint);
    }

    #[test]
    fn sparse_vehicle_rows_match_full_draw_through_resize_and_erasure() {
        let mut area = Rect::new(0, 0, 120, 4);
        let mut wire = Vec::new();
        let mut out = Terminal::new(&mut wire, area);
        let mut reference = Terminal::new(io::sink(), area);
        let mut runs = Runs::default();
        for tick in 0..7 {
            if tick == 5 {
                area.width = 180;
                reference.resize(area);
                out.resize(area);
            }
            let paint = |cx: &mut PaintCx<'_, '_>| {
                for x in 0..area.width {
                    let r = if x == 0 || x + 1 == area.width {
                        tick
                    } else {
                        x as u8
                    };
                    cx.replace_cell(
                        x.into(),
                        0,
                        "▀",
                        Style::new()
                            .fg(Color::Rgb(r, 12, 42))
                            .bg(Color::Rgb(9, 4, 2)),
                    );
                }
                if tick < 4 {
                    cx.replace_cell(10 + i32::from(tick), 1, "車", Style::new());
                }
            };
            reference.draw(paint).unwrap();
            let stats = runs.draw(&mut out, paint).unwrap();
            assert_eq!(
                out.retained_buffer().unwrap().cells(),
                reference.retained_buffer().unwrap().cells()
            );
            if tick == 6 {
                assert_eq!(stats.changed_cells, 2);
            }
        }
    }
}
