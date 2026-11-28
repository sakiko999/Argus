//! System memory cleanup: manual trigger, status feedback, and settings cards.

use super::*;
use crate::app_command::{AppCommand, HostActionError, RequestMeta, UiCommand};
use crate::frontend::widgets::{ButtonExt, ToastKind, Tone};
use argus_app::settings::MemoryCleanupPatch;
use argus_core::memory_cleanup::{MemoryCleanupItem, MemoryCleanupReport};

fn item_label(item: MemoryCleanupItem) -> String {
    match item {
        MemoryCleanupItem::WorkingSets => label("settings.memoryCleanup.scope.workingSets.title"),
        MemoryCleanupItem::StandbyList => label("settings.memoryCleanup.scope.standbyList.title"),
        MemoryCleanupItem::ModifiedList => label("settings.memoryCleanup.scope.modifiedList.title"),
        MemoryCleanupItem::SystemFileCache => {
            label("settings.memoryCleanup.scope.systemFileCache.title")
        }
    }
}

impl Desktop {
    pub(in crate::frontend) fn memory_cleanup_busy(&self) -> bool {
        self.overlay.busy.contains("cleanMemory")
    }

    pub(in crate::frontend) fn trigger_memory_cleanup(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.memory_cleanup_busy() {
            return;
        }
        if !self.privileged() {
            self.toast_with(
                ToastKind::Info,
                label("performance.memory.cleanupRequiresService"),
                8000,
                vec![(
                    label("settings.memoryCleanup.goToPrivilege"),
                    Rc::new(
                        |this: &mut Desktop, window: &mut Window, cx: &mut Context<Desktop>| {
                            this.locate_setting("privilege", "privilegedService", window, cx);
                        },
                    ),
                )],
            );
            return;
        }
        let cfg = &self.held.settings.memory_cleanup;
        let mut selected = Vec::new();
        if cfg.working_sets {
            selected.push(label("settings.memoryCleanup.scope.workingSets.title"));
        }
        if cfg.standby_list {
            selected.push(label("settings.memoryCleanup.scope.standbyList.title"));
        }
        if cfg.modified_list {
            selected.push(label("settings.memoryCleanup.scope.modifiedList.title"));
        }
        if cfg.system_file_cache {
            selected.push(label("settings.memoryCleanup.scope.systemFileCache.title"));
        }
        if selected.is_empty() {
            self.toast_with(
                ToastKind::Info,
                label("performance.memory.cleanupNoScope"),
                6000,
                vec![(
                    label("settings.memoryCleanup.openSettings"),
                    Rc::new(
                        |this: &mut Desktop, window: &mut Window, cx: &mut Context<Desktop>| {
                            this.locate_setting("memoryCleanup", "memoryCleanupScope", window, cx);
                        },
                    ),
                )],
            );
            return;
        }
        let body = tr!(
            "performance.memory.cleanConfirmBody",
            items = selected.join(" / ")
        );
        self.ask(
            label("performance.memory.cleanConfirmTitle"),
            body,
            label("performance.memory.clean"),
            false,
            |this, window, cx| {
                if this.memory_cleanup_busy() {
                    return;
                }
                this.overlay.busy.insert("cleanMemory".into());
                this.request(
                    AppCommand::CleanMemory { mask: None },
                    None,
                    RequestMeta::default(),
                    window,
                    cx,
                );
            },
            window,
            cx,
        );
    }

    pub(super) fn memory_cleanup_completed(&mut self, report: &MemoryCleanupReport) {
        self.overlay.busy.remove("cleanMemory");
        if report.timed_out {
            self.notify_toast(ToastKind::Error, label("performance.memory.cleanTimedOut"));
            return;
        }
        if report.privilege_not_held {
            self.toast_with(
                ToastKind::Error,
                label("performance.memory.cleanPrivilegeMissing"),
                10000,
                vec![(
                    label("settings.memoryCleanup.goToPrivilege"),
                    Rc::new(
                        |this: &mut Desktop, window: &mut Window, cx: &mut Context<Desktop>| {
                            this.locate_setting("privilege", "privilegedService", window, cx);
                        },
                    ),
                )],
            );
            return;
        }
        let before = theme::memory(report.available_before as f64);
        let after = theme::memory(report.available_after as f64);
        let freed = theme::memory(report.freed_bytes as f64);
        let failed: Vec<String> = report
            .items
            .iter()
            .filter(|item| !item.ok)
            .map(|item| item_label(item.item))
            .collect();
        let message = if failed.is_empty() {
            tr!(
                "performance.memory.cleanDone",
                before = before,
                after = after,
                freed = freed
            )
        } else {
            tr!(
                "performance.memory.cleanPartial",
                before = before,
                after = after,
                freed = freed,
                failed = failed.join(", ")
            )
        };
        self.notify_toast_for(
            if failed.is_empty() {
                ToastKind::Success
            } else {
                ToastKind::Info
            },
            message,
            6000,
        );
    }

    pub(super) fn memory_cleanup_failed(&mut self, error: &HostActionError, message: &str) {
        self.overlay.busy.remove("cleanMemory");
        let needs_service = matches!(
            error,
            HostActionError::Action(
                argus_core::actions::ActionError::AccessDenied
                    | argus_core::actions::ActionError::UnexpectedReply
            )
        );
        if needs_service {
            let text = if matches!(
                error,
                HostActionError::Action(argus_core::actions::ActionError::UnexpectedReply)
            ) {
                label("performance.memory.cleanServiceOutdated")
            } else {
                label("performance.memory.cleanupRequiresService")
            };
            self.toast_with(
                ToastKind::Error,
                text,
                10000,
                vec![(
                    label("settings.memoryCleanup.goToPrivilege"),
                    Rc::new(
                        |this: &mut Desktop, window: &mut Window, cx: &mut Context<Desktop>| {
                            this.locate_setting("privilege", "privilegedService", window, cx);
                        },
                    ),
                )],
            );
        } else {
            self.notify_toast(
                ToastKind::Error,
                tr!("performance.memory.cleanFailed", error = message),
            );
        }
    }

    fn patch_memory_cleanup(
        &mut self,
        patch: MemoryCleanupPatch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.request(
            AppCommand::SetMemoryCleanup { patch },
            None,
            RequestMeta::default(),
            window,
            cx,
        );
    }

    pub(super) fn memory_cleanup_cards(
        &mut self,
        cards: &mut Vec<SectionCard>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = self.nav.palette;
        let cfg = &self.held.settings.memory_cleanup;
        let interval = cfg.interval_minutes;
        let threshold = cfg.threshold_percent;
        let cooldown = cfg.cooldown_minutes;
        let working_sets = cfg.working_sets;
        let standby_list = cfg.standby_list;
        let modified_list = cfg.modified_list;
        let system_file_cache = cfg.system_file_cache;
        let auto_clean_file_cache = cfg.auto_clean_file_cache;
        let defer_when_busy = cfg.defer_when_busy;

        let privileged = self.privileged();
        let busy = self.memory_cleanup_busy();
        let (state_text, tone, note_text) = if privileged {
            (
                label("settings.memoryCleanup.status.ready"),
                "ok",
                tr!("settings.memoryCleanup.cooldownNote", minutes = cooldown),
            )
        } else {
            (
                label("settings.memoryCleanup.status.needsPrivilege"),
                "warn",
                label("performance.memory.cleanupRequiresService"),
            )
        };
        let status_controls = if !privileged {
            vec![
                self.btn(
                    "memory-cleanup-go-privilege",
                    label("settings.memoryCleanup.goToPrivilege"),
                    None,
                    Tone::Plain,
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.locate_setting("privilege", "privilegedService", window, cx);
                }))
                .into_any_element(),
            ]
        } else {
            vec![
                self.btn(
                    "memory-cleanup-run-now",
                    if busy {
                        label("performance.memory.cleaning")
                    } else {
                        label("performance.memory.clean")
                    },
                    None,
                    Tone::Plain,
                )
                .inert(busy)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.trigger_memory_cleanup(window, cx);
                }))
                .into_any_element(),
            ]
        };
        cards.push(self.feature(
            "memoryCleanupStatus",
            "MemoryIcon",
            label("settings.memoryCleanup.title"),
            label("settings.memoryCleanup.desc"),
            state_text,
            tone,
            div().child(note_text).into_any_element(),
            None,
            status_controls,
            None,
        ));

        let intervals: [(u32, &str); 4] = [
            (0, "settings.memoryCleanup.interval.off"),
            (30, "settings.memoryCleanup.interval.m30"),
            (60, "settings.memoryCleanup.interval.h1"),
            (180, "settings.memoryCleanup.interval.h3"),
        ];
        let interval_control = self.segments(
            "setting-memoryCleanupInterval",
            intervals
                .into_iter()
                .map(|(mins, key)| {
                    (
                        label(key),
                        None,
                        FrontendAction::Invoke(UiCommand::SetMemoryCleanup(MemoryCleanupPatch {
                            interval_minutes: Some(mins),
                            ..Default::default()
                        })),
                        interval == mins,
                    )
                })
                .collect(),
            cx,
        );
        cards.push(self.setting_text(
            "memoryCleanupInterval",
            "TimerIcon",
            "settings.memoryCleanup.interval.title",
            "settings.memoryCleanup.interval.desc",
            vec![interval_control],
        ));

        let (total, used, avail) = self
            .snapshot
            .as_ref()
            .map(|s| {
                (
                    s.system.mem_total as f64,
                    s.system.mem_used as f64,
                    s.system.mem_available as f64,
                )
            })
            .unwrap_or((0., 0., 0.));
        let current_pct = if total > 0. {
            (used / total * 100.).clamp(0., 100.)
        } else {
            0.
        };
        let threshold_desc = if total > 0. {
            format!(
                "{}\n{}",
                label("settings.memoryCleanup.threshold.desc"),
                tr!(
                    "settings.memoryCleanup.threshold.current",
                    percent = crate::regional::number!("{:.0}%", current_pct),
                    available = theme::memory(avail)
                )
            )
        } else {
            label("settings.memoryCleanup.threshold.desc")
        };
        let thresholds: [(u8, String); 4] = [
            (0, label("settings.memoryCleanup.threshold.off")),
            (85, "85%".into()),
            (90, "90%".into()),
            (95, "95%".into()),
        ];
        let threshold_control = self.segments(
            "setting-memoryCleanupThreshold",
            thresholds
                .into_iter()
                .map(|(pct, text)| {
                    (
                        text,
                        None,
                        FrontendAction::Invoke(UiCommand::SetMemoryCleanup(MemoryCleanupPatch {
                            threshold_percent: Some(pct),
                            ..Default::default()
                        })),
                        threshold == pct,
                    )
                })
                .collect(),
            cx,
        );
        let threshold_title = label("settings.memoryCleanup.threshold.title");
        let threshold_card = self.setting(
            "memoryCleanupThreshold",
            self.glyph("GaugeIcon"),
            threshold_title.clone(),
            Some(div().child(threshold_desc.clone()).into_any_element()),
            None,
            vec![threshold_control],
        );
        cards.push(SectionCard::new(
            threshold_card,
            vec![threshold_title, threshold_desc],
        ));

        let defer_toggle = self.toggle(
            "setting-memoryCleanupDefer",
            label("settings.memoryCleanup.defer.title"),
            defer_when_busy,
            false,
            |this, on, window, cx| {
                this.patch_memory_cleanup(
                    MemoryCleanupPatch {
                        defer_when_busy: Some(on),
                        ..Default::default()
                    },
                    window,
                    cx,
                );
            },
            window,
            cx,
        );
        cards.push(self.setting_text(
            "memoryCleanupDefer",
            "DisplayIcon",
            "settings.memoryCleanup.defer.title",
            "settings.memoryCleanup.defer.desc",
            vec![defer_toggle],
        ));

        let scope_row = |this: &Self,
                         id: &'static str,
                         title_key: &'static str,
                         desc_key: &'static str,
                         value: bool,
                         make_patch: fn(bool) -> MemoryCleanupPatch,
                         window: &mut Window,
                         cx: &mut Context<Self>| {
            let toggle = this.toggle(
                format!("setting-memoryCleanup-{id}"),
                label(title_key),
                value,
                false,
                move |this, on, window, cx| {
                    this.patch_memory_cleanup(make_patch(on), window, cx);
                },
                window,
                cx,
            );
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .py(px(8.))
                .border_t_1()
                .border_color(p.stroke)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().text_size(theme::font(13.)).child(label(title_key)))
                        .child(
                            div()
                                .mt(px(2.))
                                .text_size(theme::font(12.))
                                .text_color(p.muted)
                                .child(label(desc_key)),
                        ),
                )
                .child(toggle)
        };

        let scope_body = div()
            .flex()
            .flex_col()
            .child(scope_row(
                self,
                "workingSets",
                "settings.memoryCleanup.scope.workingSets.title",
                "settings.memoryCleanup.scope.workingSets.desc",
                working_sets,
                |on| MemoryCleanupPatch {
                    working_sets: Some(on),
                    ..Default::default()
                },
                window,
                cx,
            ))
            .child(scope_row(
                self,
                "standbyList",
                "settings.memoryCleanup.scope.standbyList.title",
                "settings.memoryCleanup.scope.standbyList.desc",
                standby_list,
                |on| MemoryCleanupPatch {
                    standby_list: Some(on),
                    ..Default::default()
                },
                window,
                cx,
            ))
            .child(scope_row(
                self,
                "modifiedList",
                "settings.memoryCleanup.scope.modifiedList.title",
                "settings.memoryCleanup.scope.modifiedList.desc",
                modified_list,
                |on| MemoryCleanupPatch {
                    modified_list: Some(on),
                    ..Default::default()
                },
                window,
                cx,
            ))
            .child(scope_row(
                self,
                "systemFileCache",
                "settings.memoryCleanup.scope.systemFileCache.title",
                "settings.memoryCleanup.scope.systemFileCache.desc",
                system_file_cache,
                |on| MemoryCleanupPatch {
                    system_file_cache: Some(on),
                    ..Default::default()
                },
                window,
                cx,
            ))
            .child(scope_row(
                self,
                "autoCleanFileCache",
                "settings.memoryCleanup.scope.autoCleanFileCache.title",
                "settings.memoryCleanup.scope.autoCleanFileCache.desc",
                auto_clean_file_cache,
                |on| MemoryCleanupPatch {
                    auto_clean_file_cache: Some(on),
                    ..Default::default()
                },
                window,
                cx,
            ))
            .into_any_element();

        cards.push(self.setting_with_body(
            "memoryCleanupScope",
            "ListIcon",
            "settings.memoryCleanup.scope.title",
            "settings.memoryCleanup.scope.desc",
            scope_body,
        ));
    }
}
