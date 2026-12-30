use super::*;
use std::time::Instant;
#[derive(Default)]
pub(super) struct Bar {
    picker: ScrollHandle,
    selected: Option<usize>,
    wave: [f32; 13],
    last_frame: Option<std::time::Instant>,
}
impl Bar {
    pub fn update(&mut self, s: &Session) {
        let selection = s.picker.then_some(s.selected);
        if self.selected != selection {
            self.selected = selection;
            if let Some(i) = selection {
                self.picker.scroll_to_top_of_item(i.saturating_sub(2));
            }
        }
        if s.mic.is_none() {
            return;
        }
        let now = std::time::Instant::now();
        let blend = self.last_frame.replace(now).map_or(1., |previous| {
            (now.duration_since(previous).as_secs_f32() / 0.065).min(1.)
        });
        for (level, pair) in self.wave.iter_mut().zip(s.levels.as_chunks::<2>().0) {
            *level += (pair[0].max(pair[1]) - *level) * blend;
        }
    }
}

pub(super) fn height(s: &Session) -> u32 {
    if !s.visible() {
        return 0;
    }
    if let Some(job) = &s.recovery {
        let msg = if s.ready_to_copy() {
            job.text()
        } else {
            &s.message
        };
        let lines: usize = msg
            .lines()
            .take(4)
            .map(|line| line.chars().count().div_ceil(48).max(1))
            .sum();
        return 88 + 15 * lines.clamp(2, 4) as u32;
    }
    if s.mic.is_none() {
        return if s.message.chars().count() > 34 {
            68
        } else {
            42
        };
    }
    let caption = if s.caption_shown { 47 } else { 0 };
    let picker = if s.picker {
        (if s.caption_shown { 39 } else { 34 }) + 30 * (s.order.len() as u32 + 1).min(6)
    } else {
        0
    };
    42 + caption + picker
}
impl View {
    fn round(&self, finish: bool) -> Stateful<Div> {
        let id = if finish { "finish" } else { "dismiss" };
        self.press(id, move |s| if finish { s.finish() } else { s.cancel() })
            .group(id)
            .w(px(30.))
            .h(px(32.))
            .flex_shrink_0()
            .justify_center()
            .child(
                center()
                    .size(px(24.))
                    .rounded_full()
                    .bg(rgb(if finish { WHITE } else { 0x3e3e3e }))
                    .group_hover(id, move |e| e.bg(rgb(if finish { MINT } else { 0x606060 })))
                    .child(if finish {
                        icon("check", 15., 0)
                    } else {
                        icon("close", 12., WHITE)
                    }),
            )
    }
    fn controls(&self, s: &Session) -> Div {
        let elapsed = s.start.elapsed().as_secs();
        let wave =
            row()
                .gap(px(2.))
                .w(px(57.))
                .flex_shrink_0()
                .children(self.bar.wave.into_iter().map(|v| {
                    div()
                        .w(px(2.5))
                        .h(px(2.5 + 16. * v))
                        .rounded_full()
                        .bg(rgb(WHITE))
                        .opacity(0.45 + (v * 3.).min(0.55))
                }));
        let mode = self
            .press("mode", |s| {
                if !s.order.is_empty() {
                    s.toggle_picker()
                }
            })
            .justify_center()
            .flex_1()
            .min_w_0()
            .gap(px(5.))
            .h(px(27.))
            .rounded_full()
            .child(
                font(11.75)
                    .font_weight(FontWeight::BOLD)
                    .truncate()
                    .child(s.mode(s.selected))
                    .text_color(rgb(if s.selected > 0 { MINT } else { 0xeeeeee })),
            )
            .when(!s.order.is_empty(), |e| {
                e.hover(|e| e.bg(rgba(0xffffff19))).child(icon(
                    if s.picker { "down" } else { "up" },
                    11.,
                    0xaaaaaa,
                ))
            });
        row()
            .gap(px(6.))
            .px(px(6.))
            .h(px(42.))
            .flex_shrink_0()
            .child(self.round(false))
            .child(
                center()
                    .w(px(9.))
                    .when(s.gesture.locked, |e| e.child(icon("locked", 10., RED)))
                    .when(!s.gesture.locked, |e| e.child(dot(7., RED))),
            )
            .child(
                font(11.5)
                    .whitespace_nowrap()
                    .font_weight(FontWeight::SEMIBOLD)
                    .ml(px(-1.))
                    .w(px(35.5))
                    .flex_shrink_0()
                    .child(format!("{:02}:{:02}", elapsed / 60, elapsed % 60)),
            )
            .child(wave)
            .child(div().w(px(1.)).h(px(15.)).bg(rgba(0xffffff29)))
            .child(mode)
            .child(self.round(true))
    }
    fn modes(&self, s: &Session) -> Div {
        let shared = self.shared.clone();
        let next = s.mode((s.selected + 1) % (s.order.len() + 1));
        let list = stack()
            .id("modes")
            .flex_1()
            .track_scroll(&self.bar.picker)
            .overflow_y_scroll()
            .on_hover(move |over, _, _| {
                if *over {
                    shared.borrow_mut().keep_picker()
                }
            })
            .children((0..=s.order.len()).map(|i| {
                let selected = i == s.selected;
                let color = if selected { MINT } else { WHITE };
                self.press(i, move |s| s.select(i, false))
                    .flex_shrink_0()
                    .h(px(30.))
                    .px(px(10.))
                    .gap(px(9.))
                    .rounded(px(8.))
                    .text_color(rgb(color))
                    .when(selected, |e| e.bg(rgba(0x66edc71f)))
                    .when(!selected, |e| e.hover(|e| e.bg(rgba(0xffffff14))))
                    .child(icon(
                        if i == 0 {
                            "type"
                        } else if selected {
                            "selected"
                        } else {
                            "folder"
                        },
                        16.,
                        color,
                    ))
                    .child(
                        font(13.)
                            .font_weight(FontWeight::MEDIUM)
                            .truncate()
                            .flex_1()
                            .min_w_0()
                            .child(s.mode(i)),
                    )
                    .child(
                        font(12.)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(0xbababa))
                            .child(if i == 0 {
                                "Local"
                            } else {
                                s.settings.agent.name()
                            }),
                    )
                    .child(icon("check", 14., color).opacity(if selected { 1. } else { 0. }))
            }));
        stack()
            .flex_1()
            .px(px(7.))
            .pt(px(if s.caption_shown { 7. } else { 12. }))
            .when(s.caption_shown, |e| {
                e.child(line().bg(rgba(0xffffff40)).mb(px(7.)))
            })
            .child(
                row()
                    .px(px(10.))
                    .justify_between()
                    .mb(px(5.))
                    .text_color(rgb(0xbcbcbc))
                    .child(
                        font(10.5)
                            .flex_shrink_0()
                            .font_weight(FontWeight::MEDIUM)
                            .child("Entire recording"),
                    )
                    .when(s.settings.cycle, |e| {
                        e.child(
                            font(10.5)
                                .font_weight(FontWeight::MEDIUM)
                                .ml(px(6.))
                                .truncate()
                                .child(format!("{} → {next}", cycle_key(s))),
                        )
                    }),
            )
            .child(list)
            .child(line().bg(rgba(0xffffff40)).mt(px(5.)))
    }
    pub(super) fn panel(&self, s: &Session) -> Div {
        let expanded = s.recovery.is_some() || s.picker || s.caption_shown || height(s) > 42;
        let mut panel = stack()
            .size_full()
            .rounded(px(if expanded { 17. } else { 21. }))
            .overflow_hidden()
            .text_color(rgb(WHITE))
            .text_size(px(12.))
            .bg(linear_gradient(
                180.,
                linear_color_stop(rgb(0x656565), 0.),
                linear_color_stop(rgb(0x2d2d2d), 1.),
            ))
            .child(
                div()
                    .absolute()
                    .inset(px(1.))
                    .rounded(px(if expanded { 16. } else { 20. }))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(rgb(0x292929), 0.),
                        linear_color_stop(rgb(0x161616), 1.),
                    )),
            );
        if s.mic.is_some() {
            if s.caption_shown {
                let text = if s.caption.is_empty() {
                    if s.levels.iter().all(|v| *v == 0.) {
                        "No signal · Check your microphone"
                    } else {
                        "Listening…"
                    }
                } else {
                    &s.caption
                };
                let tail = text
                    .chars()
                    .rev()
                    .take(180)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<String>();
                panel = panel.child(
                    stack()
                        .mt(px(12.))
                        .mb(px(1.))
                        .mx(px(15.))
                        .h(px(34.))
                        .justify_end()
                        .overflow_hidden()
                        .child(
                            font(13.)
                                .line_height(px(18.))
                                .opacity(if s.caption.is_empty() { 0.70 } else { 0.97 })
                                .flex_shrink_0()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(tail),
                        ),
                );
            }
            if s.picker {
                panel = panel.child(self.modes(s))
            }
            return panel.child(self.controls(s));
        }
        if let Some(job) = &s.recovery {
            let seconds = s
                .expires
                .unwrap()
                .saturating_duration_since(std::time::Instant::now())
                .as_secs();
            let ready = s.ready_to_copy();
            let activity = || {
                let shared = self.shared.clone();
                move || shared.borrow_mut().recovery_activity(Instant::now())
            };
            let moved = activity();
            let pressed = activity();
            let scrolled = activity();
            let action = |name: &'static str, click: fn(&mut Session)| {
                self.press(name, click)
                    .h(px(16.))
                    .px(px(7.))
                    .rounded(px(5.))
                    .bg(rgb(0x494949))
                    .text_size(px(11.))
                    .hover(|e| e.bg(rgb(0x646464)))
                    .child(name)
            };
            let mut controls = row()
                .gap(px(8.))
                .child(action("Settings", |s| s.show_settings = true))
                .child(div().flex_1())
                .child(action("Discard", Session::cancel));
            if !job.done {
                controls = controls.child(
                    self.press("retry", Session::retry)
                        .bg(rgb(0x494949))
                        .px(px(6.))
                        .h(px(16.))
                        .rounded(px(5.))
                        .text_size(px(11.))
                        .child(if job.project.is_some() {
                            format!("Retry · {}", s.settings.agent.name())
                        } else {
                            "Retry".to_owned()
                        }),
                );
            }
            if !job.text().is_empty() {
                controls = controls.child(action("Copy", Session::copy).bg(rgb(SEA)))
            }
            let msg = if ready { job.text() } else { &s.message };
            return panel
                .opacity(s.recovery_opacity(Instant::now()))
                .on_mouse_move(move |_, _, _| moved())
                .on_mouse_down(MouseButton::Left, move |_, _, _| pressed())
                .p(px(16.))
                .gap(px(12.))
                .child(
                    row()
                        .gap(px(8.))
                        .child(if ready {
                            icon("file", 15., MINT)
                        } else {
                            icon("warning", 15., 0xff9933)
                        })
                        .child(font(13.).font_weight(FontWeight::BOLD).child(if ready {
                            "Ready to copy"
                        } else {
                            "Needs attention"
                        }))
                        .child(div().flex_1())
                        .child(font(12.).opacity(0.7).child(if ready {
                            "Clears in"
                        } else {
                            "Kept for"
                        }))
                        .child(font(12.).w(px(42.)).child(format!(
                            "{}:{:02}",
                            seconds / 60,
                            seconds % 60
                        ))),
                )
                .child(
                    font(12.)
                        .id("result")
                        .on_scroll_wheel(move |_, _, _| scrolled())
                        .text_color(rgb(0xdadada))
                        .flex_1()
                        .overflow_y_scroll()
                        .child(msg.to_owned()),
                )
                .child(controls);
        }
        panel.child(
            row()
                .size_full()
                .pl(px(15.))
                .pr(px(6.))
                .gap(px(9.))
                .child(icon(
                    if s.processing.is_some() {
                        "refresh"
                    } else {
                        "mic"
                    },
                    16.,
                    WHITE,
                ))
                .child(
                    font(12.)
                        .font_weight(FontWeight::MEDIUM)
                        .flex_1()
                        .child(s.processing.unwrap_or(&s.message).to_owned()),
                )
                .when(s.selected > 0 && s.processing.is_some(), |e| {
                    e.child(
                        font(12.)
                            .max_w(px(82.))
                            .truncate()
                            .text_color(rgb(MINT))
                            .child(s.mode(s.selected)),
                    )
                })
                .when(s.processing != Some("Inserting…"), |e| {
                    e.child(self.round(false))
                }),
        )
    }
}
