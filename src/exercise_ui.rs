//! The exercise windows: what the student reads and checks, and the editor a teacher uses
//! to turn the open topology into an exercise (File → Exercise…).

use crate::app::App;
use crate::exercise::{self, Exercise, Goal};
use crate::i18n::tr;
use crate::model::{DeviceId, Topology, parse_mask};
use crate::tf;
use crate::theme::{self, pal};
use eframe::egui::{self, ComboBox, RichText, ScrollArea, TextEdit, Ui, vec2};
use std::net::Ipv4Addr;

/// The result of the last check, and the topology it was made on: stale once it changes.
pub struct Checked {
    pub topo: Topology,
    pub results: Vec<bool>,
}

/// What is being typed in the editor's "add a goal" row.
#[derive(Default)]
pub struct GoalDraft {
    kind: usize,
    from: Option<DeviceId>,
    to: String,
    mask: String,
    error: Option<String>,
}

/// The student's window: instructions, goals and a Check button.
pub fn panel(app: &mut App, ctx: &egui::Context) {
    let Some(ex) = app.topo.exercise.clone() else {
        return;
    };
    let fresh = app
        .exercise_checked
        .as_ref()
        .filter(|c| c.topo == app.topo)
        .map(|c| c.results.clone());
    let mut check = false;
    let title = if ex.title().trim().is_empty() {
        tr("Exercice", "Exercise").to_owned()
    } else {
        tf!("Exercice : {}", "Exercise: {}", ex.title())
    };
    egui::Window::new(title)
        .id(egui::Id::unique("netlix-exercise"))
        .anchor(egui::Align2::RIGHT_TOP, vec2(-16.0, 56.0))
        .default_width(340.0)
        .collapsible(true)
        .resizable(false)
        .show(ctx, |ui| {
            if !ex.instructions().trim().is_empty() {
                ui.label(RichText::new(ex.instructions()).color(pal().text));
                ui.add_space(8.0);
            }
            ui.label(theme::eyebrow(tr("Objectifs", "Goals")));
            for (i, goal) in ex.goals.iter().enumerate() {
                let (mark, color) = match fresh.as_ref().and_then(|r| r.get(i)) {
                    Some(true) => ("✔", pal().success),
                    Some(false) => ("✘", pal().error),
                    None => ("•", pal().muted),
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(mark).color(color));
                    ui.label(goal.describe(&app.topo));
                });
            }
            if ex.goals.is_empty() {
                ui.label(theme::muted(tr(
                    "Aucun objectif. L'enseignant en ajoute avec Fichier → Exercice…",
                    "No goals. A teacher adds them with File → Exercise…",
                )));
            }
            if !ex.locked.is_empty() {
                let names: Vec<String> = ex
                    .locked
                    .iter()
                    .filter_map(|id| app.topo.device(*id).map(|d| d.name.clone()))
                    .collect();
                ui.add_space(4.0);
                ui.label(theme::muted(tf!(
                    "Verrouillés : {}",
                    "Locked: {}",
                    names.join(", ")
                )));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                check = !ex.goals.is_empty()
                    && theme::primary_button(ui, tr("Vérifier", "Check")).clicked();
                if let Some(r) = &fresh {
                    let (n, total) = (r.iter().filter(|x| **x).count(), r.len());
                    let text = if n == total {
                        tr(
                            "Tous les objectifs sont atteints. Bravo !",
                            "Every goal is met. Well done!",
                        )
                        .to_owned()
                    } else {
                        tf!("{n} objectif(s) sur {total}", "{n} of {total} goals met")
                    };
                    ui.label(RichText::new(text).color(if n == total {
                        pal().success
                    } else {
                        pal().muted
                    }));
                }
            });
        });
    if check {
        app.exercise_checked = Some(Checked {
            results: exercise::check(&app.topo),
            topo: app.topo.clone(),
        });
    }
}

/// The teacher's editor, on the open topology.
pub fn editor(app: &mut App, ctx: &egui::Context) {
    if !app.exercise_editor {
        return;
    }
    let mut open = true;
    let mut remove = false;
    egui::Window::new(tr("Exercice", "Exercise"))
        .id(egui::Id::unique("netlix-exercise-editor"))
        .open(&mut open)
        .default_width(460.0)
        .collapsible(false)
        .show(ctx, |ui| {
            ScrollArea::vertical().max_height(560.0).show(ui, |ui| {
                remove = editor_form(app, ui);
            });
        });
    if remove {
        app.topo.exercise = None;
        app.exercise_checked = None;
        app.exercise_editor = false;
    }
    if !open {
        app.exercise_editor = false;
        // Opening the editor creates an exercise: drop it if nothing was written.
        if app
            .topo
            .exercise
            .as_ref()
            .is_some_and(|e| *e == Exercise::default())
        {
            app.topo.exercise = None;
        }
    }
}

fn editor_form(app: &mut App, ui: &mut Ui) -> bool {
    ui.label(theme::muted(tr(
        "Rédigez la consigne, ajoutez des objectifs que netlix vérifiera, et verrouillez les \
         appareils que l'élève ne doit pas modifier. L'exercice est enregistré avec le fichier.",
        "Write the instructions, add goals netlix will check, and lock the devices the student \
         must not change. The exercise is saved with the file.",
    )));
    ui.add_space(8.0);
    let devices: Vec<(DeviceId, String, bool, bool)> = app
        .topo
        .devices
        .iter()
        .map(|d| (d.id, d.name.clone(), d.kind.is_switch(), d.kind.is_router()))
        .collect();
    let topo_view = app.topo.clone();
    let draft = &mut app.goal_draft;
    let ex: &mut Exercise = app.topo.exercise.get_or_insert_with(Exercise::default);

    ui.label(theme::eyebrow(tr("Titre", "Title")));
    text_row(ui, "FR", &mut ex.title_fr, false);
    text_row(ui, "EN", &mut ex.title_en, false);
    ui.label(theme::eyebrow(tr("Consigne", "Instructions")));
    text_row(ui, "FR", &mut ex.instructions_fr, true);
    text_row(ui, "EN", &mut ex.instructions_en, true);

    ui.add_space(8.0);
    ui.label(theme::eyebrow(tr("Objectifs", "Goals")));
    let mut drop = None;
    for (i, g) in ex.goals.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(g.describe(&topo_view));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::ghost_button(
                    ui,
                    RichText::new(tr("Retirer", "Remove")).color(pal().error),
                )
                .clicked()
                {
                    drop = Some(i);
                }
            });
        });
    }
    if let Some(i) = drop {
        ex.goals.remove(i);
    }

    theme::group_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let kinds = [
            tr("Ping réussi", "Ping succeeds"),
            tr("Ping impossible", "Ping fails"),
            tr("Route présente", "Route exists"),
        ];
        ui.horizontal(|ui| {
            ComboBox::from_id_salt("goal-kind")
                .selected_text(kinds[draft.kind])
                .show_ui(ui, |ui| {
                    for (i, k) in kinds.iter().enumerate() {
                        ui.selectable_value(&mut draft.kind, i, *k);
                    }
                });
            let route = draft.kind == 2;
            let chosen = draft
                .from
                .and_then(|id| devices.iter().find(|d| d.0 == id))
                .map_or_else(|| tr("Appareil", "Device").to_owned(), |d| d.1.clone());
            ComboBox::from_id_salt("goal-from")
                .selected_text(chosen)
                .show_ui(ui, |ui| {
                    for (id, name, switch, router) in &devices {
                        if !*switch && (!route || *router) {
                            ui.selectable_value(&mut draft.from, Some(*id), name);
                        }
                    }
                });
        });
        let route = draft.kind == 2;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if route {
                    tr("Réseau", "Network")
                } else {
                    tr("Vers l'IP", "To IP")
                })
                .color(pal().muted),
            );
            ui.add(
                TextEdit::singleline(&mut draft.to)
                    .desired_width(140.0)
                    .hint_text("10.0.2.10"),
            );
            if route {
                ui.label(RichText::new(tr("Masque", "Mask")).color(pal().muted));
                ui.add(
                    TextEdit::singleline(&mut draft.mask)
                        .desired_width(110.0)
                        .hint_text("/24"),
                );
            }
        });
        if ui.button(tr("Ajouter l'objectif", "Add goal")).clicked() {
            match parse_goal(draft) {
                Ok(g) => {
                    ex.goals.push(g);
                    *draft = GoalDraft {
                        kind: draft.kind,
                        ..Default::default()
                    };
                }
                Err(e) => draft.error = Some(e),
            }
        }
        if let Some(e) = &draft.error {
            ui.label(RichText::new(e).small().color(pal().error));
        }
    });

    ui.add_space(8.0);
    ui.label(theme::eyebrow(tr(
        "Appareils verrouillés",
        "Locked devices",
    )));
    ui.horizontal_wrapped(|ui| {
        for (id, name, ..) in &devices {
            let mut on = ex.locked.contains(id);
            if ui.checkbox(&mut on, name).changed() {
                if on {
                    ex.locked.push(*id);
                } else {
                    ex.locked.retain(|x| x != id);
                }
            }
        }
    });
    ui.add_space(12.0);
    theme::ghost_button(
        ui,
        RichText::new(tr("Retirer l'exercice", "Remove the exercise")).color(pal().error),
    )
    .clicked()
}

fn text_row(ui: &mut Ui, label: &str, text: &mut String, multiline: bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).monospace().color(pal().muted));
        let edit = if multiline {
            TextEdit::multiline(text).desired_rows(3)
        } else {
            TextEdit::singleline(text)
        };
        ui.add(edit.desired_width(f32::INFINITY));
    });
}

fn parse_goal(d: &GoalDraft) -> Result<Goal, String> {
    let from = d
        .from
        .ok_or_else(|| tr("Choisissez un appareil.", "Choose a device.").to_owned())?;
    let ip: Ipv4Addr = d.to.trim().parse().map_err(|_| {
        tr(
            "Saisissez une adresse IPv4, par exemple 10.0.2.10.",
            "Enter an IPv4 address, e.g. 10.0.2.10.",
        )
        .to_owned()
    })?;
    Ok(match d.kind {
        0 => Goal::Reach { from, to: ip },
        1 => Goal::Isolated { from, to: ip },
        _ => {
            let prefix = parse_mask(&d.mask).ok_or_else(|| {
                tr(
                    "Masque invalide (255.255.255.0 ou /24).",
                    "Invalid mask (255.255.255.0 or /24).",
                )
                .to_owned()
            })?;
            Goal::Route {
                device: from,
                dest: ip,
                prefix,
            }
        }
    })
}
