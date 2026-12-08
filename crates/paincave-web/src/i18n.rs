//! Bilingual French-first localization (`fr-CA` default, `en` secondary).

/// Active UI language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Locale {
    #[default]
    FrCa,
    En,
}

impl Locale {
    /// HTML `lang` attribute / storage string.
    pub fn code(self) -> &'static str {
        match self {
            Self::FrCa => "fr-CA",
            Self::En => "en",
        }
    }

    /// Short header badge text (`FR` / `EN`).
    pub fn short_label(self) -> &'static str {
        match self {
            Self::FrCa => "FR",
            Self::En => "EN",
        }
    }

    /// Parse stored locale code (`"en"` -> `En`, anything else -> `FrCa`).
    pub fn from_code(s: &str) -> Self {
        if s.eq_ignore_ascii_case("en") {
            Self::En
        } else {
            Self::FrCa
        }
    }

    /// Flip between Quebec French and English.
    pub fn toggled(self) -> Self {
        match self {
            Self::FrCa => Self::En,
            Self::En => Self::FrCa,
        }
    }
}

/// Persist locale & update `<html lang>` on WASM.
#[cfg(target_arch = "wasm32")]
pub fn persist_locale(locale: Locale) {
    if let Some(win) = web_sys::window() {
        if let Some(doc) = win.document()
            && let Some(el) = doc.document_element()
        {
            let _ = el.set_attribute("lang", locale.code());
        }
        if let Ok(Some(storage)) = win.local_storage() {
            let _ = storage.set_item("paincave_locale", locale.code());
        }
    }
}

/// Read stored locale on startup (`fr-CA` default), sync `<html lang>`, and clear any legacy theme override.
#[cfg(target_arch = "wasm32")]
pub fn load_initial_locale() -> Locale {
    let mut loc = Locale::FrCa;
    if let Some(win) = web_sys::window() {
        if let Ok(Some(storage)) = win.local_storage() {
            let _ = storage.remove_item("paincave_theme");
            if let Ok(Some(val)) = storage.get_item("paincave_locale") {
                loc = Locale::from_code(&val);
            }
        }
        if let Some(doc) = win.document()
            && let Some(el) = doc.document_element()
        {
            let _ = el.class_list().remove_1("dark");
            let _ = el.set_attribute("lang", loc.code());
        }
    }
    loc
}

/// Translate sport slug (`"cycling"`, `"running"`, `"strength"`, `"mobility"`, `"all"`).
pub fn tr_sport(locale: Locale, sport: &str) -> &'static str {
    match sport {
        "all" => tr(locale, "sport.all"),
        "cycling" => tr(locale, "sport.cycling"),
        "running" => tr(locale, "sport.running"),
        "strength" => tr(locale, "sport.strength"),
        "mobility" => tr(locale, "sport.mobility"),
        _ => tr(locale, "sport.other"),
    }
}

/// Translate workout category slugs for French-first UI labels.
pub fn tr_category(locale: Locale, category: &str) -> &'static str {
    match category {
        "recovery" => tr(locale, "filters.cat_recovery"),
        "endurance" => tr(locale, "filters.cat_endurance"),
        "tempo" => tr(locale, "filters.cat_tempo"),
        "sweet_spot" => tr(locale, "filters.cat_sweet_spot"),
        "threshold" => tr(locale, "filters.cat_threshold"),
        "vo2max" => tr(locale, "filters.cat_vo2max"),
        "anaerobic" => tr(locale, "filters.cat_anaerobic"),
        "sprint" => tr(locale, "filters.cat_sprint"),
        "strength" => tr(locale, "filters.cat_strength"),
        "custom" => tr(locale, "filters.cat_custom"),
        _ => tr(locale, "filters.cat_custom"),
    }
}

/// Translate plan/sync/interval status values.
pub fn tr_status(locale: Locale, status: &str) -> &'static str {
    match status {
        "planned" => tr(locale, "status.planned"),
        "completed" => tr(locale, "status.completed"),
        "skipped" => tr(locale, "status.skipped"),
        "partial" => tr(locale, "status.partial"),
        "not_connected" => tr(locale, "settings.not_connected"),
        "pending" => tr(locale, "status.pending"),
        "uploaded" => tr(locale, "status.uploaded"),
        "queued" => tr(locale, "status.queued"),
        "failed" => tr(locale, "status.failed"),
        _ => tr(locale, "status.other"),
    }
}

/// Translate activity ingestion source values.
pub fn tr_source(locale: Locale, source: &str) -> &'static str {
    match source {
        "indoor_bridge" => tr(locale, "activity.source_bridge"),
        "external_sync" => tr(locale, "activity.source_sync"),
        "fit_upload" | "manual_fit" => tr(locale, "activity.source_fit"),
        "manual" => tr(locale, "activity.source_manual"),
        _ => tr(locale, "activity.source_other"),
    }
}

/// Translate athlete memory note categories.
pub fn tr_note_category(locale: Locale, cat: &str) -> &'static str {
    match cat {
        "goal" => tr(locale, "note.cat_goal"),
        "injury" => tr(locale, "note.cat_injury"),
        "schedule" => tr(locale, "note.cat_schedule"),
        "preference" => tr(locale, "note.cat_preference"),
        "equipment" => tr(locale, "note.cat_equipment"),
        "health" => tr(locale, "note.cat_health"),
        "training" => tr(locale, "note.cat_training"),
        "recovery" => tr(locale, "note.cat_recovery"),
        _ => tr(locale, "note.cat_general"),
    }
}

/// Translate device/MCP API token scopes.
pub fn tr_token_scope(locale: Locale, scope: &str) -> &'static str {
    match scope {
        "importer" => tr(locale, "settings.scope_importer"),
        "mcp" => tr(locale, "settings.scope_mcp"),
        "bridge" => tr(locale, "settings.scope_bridge"),
        _ => tr(locale, "status.other"),
    }
}

/// Translate training block phase names.
pub fn tr_phase(locale: Locale, phase: &str) -> &'static str {
    match phase {
        "base" => tr(locale, "phase.base"),
        "build" => tr(locale, "phase.build"),
        "peak" => tr(locale, "phase.peak"),
        "taper" => tr(locale, "phase.taper"),
        "recovery" => tr(locale, "phase.recovery"),
        _ => tr(locale, "phase.base"),
    }
}

/// Translate any UI message key in the active locale.
pub fn tr(locale: Locale, key: &str) -> &'static str {
    let pair: (&'static str, &'static str) = match key {
        "common.loading" => ("Chargement de PainCave...", "Loading PainCave..."),
        "common.athlete" => ("Athlète", "Athlete"),
        "common.saving" => ("Enregistrement...", "Saving..."),
        "common.copy" => ("Copier", "Copy"),
        "common.copied" => ("Copié!", "Copied!"),
        "common.cancel" => ("Annuler", "Cancel"),
        "common.confirm" => ("Confirmer?", "Confirm?"),
        "common.close" => ("Fermer", "Close"),
        "common.load" => ("Charger", "Load"),
        "common.clear" => ("Effacer", "Clear"),
        "common.retry" => ("Réessayer", "Retry"),
        "common.today" => ("Aujourd'hui", "Today"),
        "common.all" => ("Tout", "All"),
        "common.none" => ("Aucun", "None"),
        "common.open" => ("Libre", "Open"),
        "common.duration" => ("Durée", "Duration"),
        "common.distance" => ("Distance", "Distance"),
        "common.target" => ("Cible", "Target"),
        "common.actual" => ("Réel", "Actual"),
        "common.status" => ("Statut", "Status"),
        "common.cadence" => ("Cadence", "Cadence"),
        "common.speed" => ("Vitesse", "Speed"),
        "common.power" => ("Puissance", "Power"),
        "common.heart_rate" => ("Fréquence cardiaque", "Heart Rate"),
        "common.pace" => ("Allure", "Pace"),
        "common.weight" => ("Poids", "Weight"),
        "common.actions" => ("Actions", "Actions"),
        "common.delete" => ("Supprimer", "Delete"),
        "common.date" => ("Date", "Date"),
        "common.name" => ("Nom", "Name"),
        "common.category" => ("Catégorie", "Category"),
        "common.sport" => ("Sport", "Sport"),
        "common.step" => ("Étape", "Step"),
        "common.effort" => ("Effort", "Effort"),
        "common.rest" => ("Repos", "Rest"),
        "common.exercise" => ("Exercice", "Exercise"),
        "common.sets_reps" => ("Séries × Rép.", "Sets × Reps"),
        "common.created" => ("Créé le", "Created"),
        "nav.overview" => ("Aperçu", "Overview"),
        "nav.calendar" => ("Calendrier", "Calendar"),
        "nav.workouts" => ("Entraînements", "Workouts"),
        "nav.trends" => ("Tendances", "Trends"),
        "nav.measurements" => ("Mesures", "Measurements"),
        "nav.settings" => ("Réglages", "Settings"),
        "nav.trainer_app" => ("PainCave : Base d'entraînement", "PainCave: Trainer"),
        "nav.trainer_short" => ("Base d'entraînement", "Trainer"),
        "nav.back_to_overview" => ("← Retour à l'aperçu", "← Back to Overview"),
        "nav.live_ride" => ("Séance en direct", "Live Ride"),
        "nav.live_ride_desc" => (
            "ERG, pente, résistance et télémétrie en temps réel",
            "ERG, slope, resistance & live telemetry",
        ),
        "nav.routes" => ("Parcours", "Routes"),
        "nav.routes_desc" => (
            "GPX, mode SIM et profils d'élévation",
            "GPX climbs, SIM mode & elevation profiles",
        ),
        "nav.bridge" => ("Passerelle", "Bridge"),
        "nav.bridge_desc" => (
            "Connexion locale de la base et envoi Strava",
            "Local trainer bridge & Strava auto-upload",
        ),
        "measurements.title" => ("Mesures en direct", "Live Measurements"),
        "measurements.subtitle" => (
            "Télémétrie Polar H10 : FC, RR, ECG et accéléromètre",
            "Polar H10 live telemetry: HR, RR, ECG, and accelerometer",
        ),
        "measurements.view_trends" => ("Voir les tendances", "View Trends"),
        "measurements.polar_title" => (
            "Polar H10 — Mesure au repos",
            "Polar H10 — Resting Measurement",
        ),
        "measurements.ready" => ("Prêt", "Ready"),
        "measurements.measuring" => ("Mesure en cours", "Measuring"),
        "measurements.complete" => ("Mesure terminée", "Measurement complete"),
        "measurements.cancelled" => ("Mesure annulée", "Measurement cancelled"),
        "measurements.insufficient" => ("Données insuffisantes", "Insufficient data"),
        "measurements.duration" => ("Durée", "Duration"),
        "measurements.current_hr" => ("FC actuelle", "Current HR"),
        "measurements.last_rr" => ("Dernier RR", "Latest RR"),
        "measurements.rr_count" => ("intervalles RR", "RR intervals"),
        "measurements.ecg_streaming" => ("Flux actif", "Streaming"),
        "measurements.ecg_captured" => ("Données captées", "Data captured"),
        "measurements.ecg_unavailable" => ("Non disponible", "Unavailable"),
        "measurements.start" => ("Commencer la mesure", "Start measurement"),
        "measurements.hr_chart" => ("Fréquence cardiaque", "Heart Rate"),
        "measurements.rr_chart" => ("Intervalles RR", "RR Intervals"),
        "measurements.ecg_chart" => ("ECG brut — PMD Polar", "Raw ECG — Polar PMD"),
        "measurements.acc_x" => ("Accélération X", "Accelerometer X"),
        "measurements.acc_y" => ("Accélération Y", "Accelerometer Y"),
        "measurements.acc_z" => ("Accélération Z", "Accelerometer Z"),
        "measurements.waiting_data" => (
            "En attente de données du Polar H10...",
            "Waiting for Polar H10 data...",
        ),
        "measurements.recent_samples" => ("Échantillons récents", "Recent samples"),
        "measurements.latest" => ("Dernière valeur", "Latest"),
        "measurements.stream_selected" => ("Stream sélectionné", "Stream selected"),
        "measurements.stop_streams" => ("Arrêter les flux", "Stop streams"),
        "measurements.battery" => ("Batterie", "Battery"),
        "nav.bridge_connected" => ("Base connectée", "Bridge Connected"),
        "nav.bridge_offline" => ("Base hors ligne", "Bridge Offline"),
        "nav.loaded" => ("Chargé", "Loaded"),
        "overview.title" => ("Aperçu santé et entraînement", "Health & Training Overview"),
        "overview.subtitle" => (
            "Toutes vos données physiologiques, séances multisports et mémoire IA au même endroit.",
            "Your readiness biometrics, multi-sport training log, and AI memory in one place.",
        ),
        "overview.dashboard_title" => ("Votre tableau de bord", "Your Dashboard"),
        "overview.dashboard_subtitle" => (
            "Votre santé, votre charge d'entraînement et vos prochaines séances.",
            "Your health, training load, and upcoming sessions.",
        ),
        "overview.today_label" => ("Aujourd'hui", "Today"),
        "overview.today_session" => ("Séance du jour", "Today's session"),
        "overview.no_today_session" => (
            "Aucune séance vélo planifiée aujourd'hui",
            "No cycling session planned today",
        ),
        "overview.ready_to_start" => ("Prêt à commencer", "Ready to start"),
        "overview.train_now" => ("S'entraîner maintenant", "Train now"),
        "overview.train_now_hint" => ("Lancer la base d'entraînement", "Start the trainer"),
        "overview.take_hrv" => ("Prendre la VFC", "Take HRV"),
        "overview.take_hrv_hint" => ("Mesure au repos Polar H10", "Polar H10 resting measurement"),
        "overview.open_calendar" => ("Voir le calendrier", "View calendar"),
        "overview.open_calendar_hint" => {
            ("Planifier ou revoir une séance", "Plan or review a session")
        }
        "overview.open_workouts_hint" => {
            ("Choisir ou lancer une séance", "Choose or start a workout")
        }
        "overview.import_fit_hint" => ("Importer une activité", "Import an activity"),
        "overview.what_done" => ("Ce que vous avez fait", "What you've done"),
        "overview.view_all" => ("Tout voir", "View all"),
        "overview.week_title" => ("Cette semaine", "This week"),
        "overview.next_up" => ("À venir", "Coming up"),
        "overview.no_week_sessions" => (
            "Rien de planifié cette semaine",
            "Nothing planned this week",
        ),
        "overview.readiness_title" => ("Votre récupération", "Your readiness"),
        "overview.training_load_title" => ("Charge d'entraînement", "Training load"),
        "overview.weekday_mon" => ("Lun", "Mon"),
        "overview.weekday_tue" => ("Mar", "Tue"),
        "overview.weekday_wed" => ("Mer", "Wed"),
        "overview.weekday_thu" => ("Jeu", "Thu"),
        "overview.weekday_fri" => ("Ven", "Fri"),
        "overview.weekday_sat" => ("Sam", "Sat"),
        "overview.weekday_sun" => ("Dim", "Sun"),
        "overview.open_trainer" => (
            "Ouvrir PainCave : Base d'entraînement",
            "Open PainCave: Trainer",
        ),
        "overview.readiness_section" => ("Récupération et biométrie", "Readiness & Biometrics"),
        "overview.no_biometrics" => (
            "Aucune donnée biométrique encore. Connectez Garmin Connect dans les réglages pour synchroniser automatiquement VFC, sommeil et fréquence cardiaque au repos.",
            "No biometrics synced yet. Connect Garmin Connect in Settings to auto-sync overnight HRV, sleep, and resting heart rate.",
        ),
        "overview.hrv_7d" => ("VFC (moy. 7 j)", "HRV (7d Avg)"),
        "overview.vs_baseline" => ("vs ligne de base", "vs baseline"),
        "overview.rhr_7d" => ("FC au repos (7 j)", "Resting HR (7d)"),
        "overview.sleep_7d" => ("Sommeil (moy. 7 j)", "Sleep (7d Avg)"),
        "overview.sleep_score" => ("Score", "Score"),
        "overview.body_battery" => ("Énergie (pic)", "Body Battery Peak"),
        "overview.bio_hover_hint" => (
            "Survolez les barres quotidiennes pour inspecter VFC, FC repos, sommeil et Body Battery",
            "Hover daily readiness bars to inspect HRV, RHR, sleep & Body Battery",
        ),
        "overview.hrv_short" => ("VFC", "HRV"),
        "overview.rhr_short" => ("FC repos", "RHR"),
        "overview.sleep_short" => ("Sommeil", "Sleep"),
        "overview.bb_short" => ("Énergie", "BB"),
        "overview.uploading" => ("Téléversement de l'activité...", "Uploading activity..."),
        "overview.uploaded" => ("Séance enregistrée", "Uploaded activity"),
        "overview.load_section" => ("Charge et forme", "Training Load & Form"),
        "overview.ctl" => ("Forme (CTL)", "Fitness (CTL)"),
        "overview.atl" => ("Fatigue (ATL)", "Fatigue (ATL)"),
        "overview.tsb" => ("Fraîcheur (TSB)", "Form (TSB)"),
        "overview.ramp_7d" => ("Progression 7 j", "7d Ramp"),
        "overview.upcoming_section" => ("Séances à venir (7 j)", "Upcoming Sessions (7d)"),
        "overview.no_upcoming" => (
            "Aucune séance planifiée cette semaine. Glissez une séance au calendrier ou demandez à votre IA via MCP.",
            "No sessions planned this week. Drag a workout on the Calendar or ask your AI via MCP.",
        ),
        "overview.recent_section" => ("Activités récentes", "Recent Activities"),
        "overview.no_recent" => (
            "Aucune activité enregistrée pour l'instant.",
            "No activities recorded yet.",
        ),
        "overview.memory_section" => ("Mémoire IA", "AI Memory"),
        "overview.memory_hint" => (
            "Repères durables enregistrés par votre IA à partir de vos échanges (blessures, préférences, objectifs, récupération).",
            "Durable context saved by your AI from chat (injuries, preferences, goals, recovery context).",
        ),
        "overview.no_memory" => (
            "Aucun repère actif. Mentionnez un objectif, une sensibilité ou une contrainte à votre IA pour qu'elle le retienne ici.",
            "No active memory items yet. Tell your AI about a goal, niggle, or constraint to persist it here.",
        ),
        "overview.archive" => ("Archiver", "Archive"),
        "overview.mcp_section" => ("Accès IA (Remote MCP)", "AI Access (Remote MCP)"),
        "overview.mcp_hint" => (
            "Connectez Claude, ChatGPT ou Gemini à ce point d'accès pour interroger vos données et créer des entraînements vélo, course ou musculation.",
            "Connect Claude, ChatGPT, or Gemini to this endpoint to read your health brief and create bike, run, or strength workouts.",
        ),
        "overview.copy_url" => ("Copier l'URL", "Copy URL"),
        "overview.copied" => ("Copié!", "Copied!"),
        "overview.go_settings" => ("Gérer les connexions", "Manage Connections"),
        "sport.all" => ("Tous les sports", "All Sports"),
        "sport.cycling" => ("Vélo", "Cycling"),
        "sport.running" => ("Course", "Running"),
        "sport.strength" => ("Musculation", "Strength"),
        "sport.mobility" => ("Mobilité", "Mobility"),
        "sport.other" => ("Autre", "Other"),
        "status.planned" => ("Planifiée", "Planned"),
        "status.completed" => ("Complétée", "Completed"),
        "status.skipped" => ("Passée", "Skipped"),
        "status.partial" => ("Partielle", "Partial"),
        "status.pending" => ("En attente", "Pending"),
        "status.uploaded" => ("Envoyé", "Uploaded"),
        "status.queued" => ("En file", "Queued"),
        "status.failed" => ("Échec", "Failed"),
        "status.other" => ("Autre", "Other"),
        "phase.base" => ("Base", "Base"),
        "phase.build" => ("Développement", "Build"),
        "phase.peak" => ("Affûtage / Pic", "Peak"),
        "phase.taper" => ("Relâchement", "Taper"),
        "phase.recovery" => ("Récupération", "Recovery"),
        "calendar.title" => ("Calendrier d'entraînement", "Training Calendar"),
        "calendar.schedule_btn" => ("+ Planifier une séance", "+ Schedule Workout"),
        "calendar.close_scheduler" => ("Fermer", "Close Scheduler"),
        "calendar.dock_title" => ("Séances à planifier", "Workout Dock"),
        "calendar.hide_dock" => ("Masquer la palette", "Hide Dock"),
        "calendar.show_dock" => ("Afficher la palette", "Show Dock"),
        "calendar.tab_library" => ("Mes entraînements", "My Workouts"),
        "calendar.tab_templates" => ("Modèles rapides", "Quick Templates"),
        "calendar.drag_hint" => (
            "Cliquer pour inspecter · Glisser sur une date · Alt+Clic pour tamponner plusieurs jours",
            "Click to expand · Drag onto any date · Alt+Click to stamp multiple days",
        ),
        "calendar.stamp_multi" => ("Tamponner plusieurs jours", "Stamp Multiple Days"),
        "calendar.stamp_active" => ("Mode tampon actif", "Stamp Mode Active"),
        "calendar.alt_click_hint" => ("Alt+Clic : multi-jours", "Alt+Click: multi-day"),
        "calendar.steps_more" => ("autres étapes", "more steps"),
        "calendar.drop_schedule" => ("Planifier", "Schedule"),
        "calendar.drop_replace" => ("Remplacer", "Replace"),
        "calendar.drop_move" => ("Déplacer ici", "Move here"),
        "calendar.drop_swap" => ("Échanger", "Swap"),
        "calendar.drop_copy" => ("Copier ici", "Copy here"),
        "calendar.drop_unschedule" => (
            "Déposez ici pour retirer du calendrier",
            "Drop here to remove from calendar",
        ),
        "calendar.armed_hint" => (
            "Tampon multi-jours (Échap pour terminer) — cliquez sur des dates :",
            "Multi-day stamp (Esc to finish) — click dates:",
        ),
        "calendar.done" => ("Terminer", "Done"),
        "calendar.prev_week" => ("◀ -1 sem.", "◀ -1 wk"),
        "calendar.next_week" => ("+1 sem. ▶", "+1 wk ▶"),
        "calendar.completed_short" => ("complétées", "completed"),
        "calendar.done_short" => ("faites", "done"),
        "calendar.planned_short" => ("planifiées", "planned"),
        "calendar.filter_placeholder" => ("Filtrer les séances...", "Filter workouts..."),
        "calendar.go" => ("Lancer", "Go"),
        "calendar.scheduled_msg" => ("Planifié :", "Scheduled:"),
        "calendar.copied_msg" => ("Copié :", "Copied:"),
        "calendar.swapped_msg" => ("Échangé :", "Swapped:"),
        "calendar.moved_msg" => ("Déplacé :", "Moved:"),
        "calendar.removed_msg" => ("Retiré :", "Removed:"),
        "calendar.planned" => ("Séances planifiées", "Planned Workouts"),
        "calendar.completed" => ("Activités complétées", "Completed Activities"),
        "calendar.no_planned" => (
            "Aucune séance planifiée pour cette période. Glissez un modèle sur une date ou utilisez votre IA via MCP.",
            "No planned sessions in this window. Drag a workout onto a date or use Remote MCP.",
        ),
        "calendar.no_completed" => (
            "Aucune activité enregistrée pour cette période.",
            "No completed activities recorded in this window yet.",
        ),
        "calendar.load_trainer" => ("Lancer sur la base", "Load on Trainer"),
        "calendar.remove" => ("Retirer", "Remove"),
        "calendar.delete" => ("Supprimer", "Delete"),
        "calendar.skip" => ("Passer", "Skip"),
        "calendar.restore" => ("Rétablir", "Restore"),
        "workouts.title" => ("Bibliothèque d'entraînements", "Workout Library"),
        "workouts.subtitle" => (
            "Choisissez, planifiez ou lancez votre prochaine séance.",
            "Choose, plan, or start your next workout.",
        ),
        "workouts.create_new" => ("Nouvel entraînement", "New Workout"),
        "workouts.today_empty" => (
            "Aucune séance planifiée aujourd'hui.",
            "Nothing planned for today.",
        ),
        "workouts.start_today" => ("Lancer aujourd'hui", "Start Today"),
        "workouts.more" => ("Plus", "More"),
        "workouts.schedule_date" => ("Date de planification", "Schedule date"),
        "workouts.schedule" => ("Planifier", "Schedule"),
        "workouts.load_trainer" => ("Lancer sur la base", "Load on Trainer"),
        "workouts.delete" => ("Supprimer", "Delete"),
        "workouts.import_btn" => ("Importer .zwo / .erg / .mrc", "Import .zwo / .erg / .mrc"),
        "workouts.search_placeholder" => (
            "Rechercher nom, description, catégorie...",
            "Search name, description, category...",
        ),
        "workouts.grouped" => ("Groupé", "Grouped"),
        "workouts.flat" => ("Toutes les cartes", "All Cards"),
        "workouts.reset_filters" => ("Réinitialiser les filtres", "Reset filters"),
        "workouts.empty" => ("Aucun entraînement enregistré.", "No saved workouts yet."),
        "workouts.inspect_steps" => ("Voir les étapes", "Inspect Steps"),
        "workouts.hide_steps" => ("Masquer les étapes", "Hide Steps"),
        "workouts.imported" => ("Importé :", "Imported:"),
        "workouts.enter_name" => ("Entrez un nom d'entraînement", "Enter a workout name"),
        "workouts.saved" => ("Enregistré :", "Saved:"),
        "workouts.quick_templates" => ("Modèles rapides :", "Quick templates:"),
        "workouts.duration_min" => ("Durée (min)", "Duration (min)"),
        "workouts.target_ftp" => ("Cible (% FTP)", "Target (% FTP)"),
        "workouts.intervals" => ("Intervalles", "Intervals"),
        "workouts.create_btn" => ("+ Créer l'entraînement", "+ Create Workout"),
        "workouts.edit" => ("Modifier", "Edit"),
        "workouts.edit_title" => ("Modifier l’entraînement", "Edit Workout"),
        "workouts.description" => ("Description", "Description"),
        "workouts.edit_intervals" => ("Étapes de l’entraînement", "Workout Steps"),
        "workouts.edit_interval_hint" => (
            "Cliquez une étape pour la modifier.",
            "Click an interval or step to edit it.",
        ),
        "workouts.edit_interval" => ("Modifier cette étape", "Edit This Step"),
        "workouts.reset_interval" => ("Réinitialiser", "Reset"),
        "workouts.apply_interval" => ("Appliquer à l’étape", "Apply Changes"),
        "workouts.interval_updated" => (
            "Modification appliquée au profil.",
            "Change applied to the workout profile.",
        ),
        "workouts.duration_seconds" => ("Durée (sec)", "Duration (sec)"),
        "workouts.target_mode" => ("Mode de cible", "Target Mode"),
        "workouts.target_ftp_short" => ("% FTP", "% FTP"),
        "workouts.target_watts" => ("Watts", "Watts"),
        "workouts.start_ftp" => ("Début (% FTP)", "Start (% FTP)"),
        "workouts.end_ftp" => ("Fin (% FTP)", "End (% FTP)"),
        "workouts.start_watts" => ("Début (W)", "Start (W)"),
        "workouts.end_watts" => ("Fin (W)", "End (W)"),
        "workouts.grade_percent" => ("Pente (%)", "Grade (%)"),
        "workouts.resistance_percent" => ("Résistance (%)", "Resistance (%)"),
        "workouts.cadence" => ("Cadence (rpm)", "Cadence (rpm)"),
        "workouts.overwrite" => ("Remplacer l’original", "Overwrite Original"),
        "workouts.save_as_copy" => ("Enregistrer une copie", "Save as Copy"),
        "workouts.copy_name" => ("Nom de la copie", "Copy Name"),
        "workouts.edited_saved" => ("Entraînement remplacé :", "Workout overwritten:"),
        "workouts.copied_saved" => ("Copie de l’entraînement créée :", "Workout copy saved:"),
        "workouts.cancel_edit" => ("Annuler la modification", "Cancel Editing"),
        "workouts.copy_name_suffix" => (" — copie", " — copy"),
        "workouts.copy_name_required" => (
            "La copie doit avoir un nouveau nom.",
            "The copy must have a new name.",
        ),
        "workouts.edit_only_cycling" => (
            "Seules les séances vélo peuvent être modifiées dans cette version.",
            "Only cycling workouts can be edited in this version.",
        ),
        "workouts.edit_load_failed" => (
            "Impossible de recharger l’entraînement depuis le serveur. Utilisation des données déjà affichées.",
            "Could not reload the workout from the server. Using the displayed workout data.",
        ),
        "workouts.filter_type" => ("Filtrer le type d’entraînement", "Filter workout type"),
        "workouts.filter_duration" => ("Filtrer la durée", "Filter duration"),
        "workouts.filter_intensity" => ("Filtrer l’intensité", "Filter intensity"),
        "workouts.filter_sort" => ("Trier les entraînements", "Sort workouts"),
        "workouts.step_warmup" => ("Échauffement", "Warm-up"),
        "workouts.step_work" => ("Effort", "Work"),
        "workouts.step_recovery" => ("Récupération", "Recovery"),
        "workouts.step_cooldown" => ("Retour au calme", "Cool-down"),
        "workouts.step_main_set" => ("Séquence principale", "Main Set"),
        "workouts.builder_description" => (
            "Séance créée avec le constructeur.",
            "Workout created with the builder.",
        ),
        "workouts.target_pace" => ("Allure cible", "Target Pace"),
        "workouts.builder_preview" => ("Aperçu", "Preview"),
        "workouts.tpl_sweetspot" => ("Sweet Spot 3x8m", "Sweet Spot 3x8m"),
        "workouts.tpl_threshold" => ("Seuil 2x15m", "Threshold 2x15m"),
        "workouts.tpl_vo2" => ("VO2max 5x3m", "VO2max 5x3m"),
        "workouts.tpl_endurance" => ("Endurance 60m", "Endurance 60m"),
        "trends.title" => ("Tendances santé et charge", "Health & Load Trends"),
        "trends.upload_fit" => ("Importer un fichier .FIT", "Upload Outdoor .FIT"),
        "trends.pmc_title" => (
            "Charge et forme (CTL / ATL / TSB)",
            "Performance Management Chart",
        ),
        "trends.mmp_title" => (
            "Courbe de puissance maximale (42 j vs 90 j)",
            "Mean Maximal Power Curve (42d vs 90d)",
        ),
        "trends.weekly_title" => (
            "Volume hebdomadaire (Charge et heures)",
            "Weekly Training Load (TSS & Hours)",
        ),
        "trends.recent_activities" => ("Activités récentes", "Recent Activities"),
        "trends.activity_detail" => ("Détails de la séance", "Activity & Split Detail"),
        "trends.select_prompt" => (
            "Sélectionnez une activité pour inspecter la courbe FC/puissance, les zones, les tours ou intervalles, l'effort RPE et le fichier .FIT.",
            "Select an activity to inspect its Power/HR chart, zones, laps/intervals, RPE rating, and sync status.",
        ),
        "trends.retry_strava" => ("Réessayer Strava", "Retry Strava"),
        "trends.uploading_fit" => (
            "Téléversement du fichier .FIT...",
            "Uploading FIT activity...",
        ),
        "trends.filter_activities" => ("Filtrer les activités...", "Filter activities..."),
        "trends.day_suffix" => ("j", "d"),
        "trends.load_error" => (
            "Impossible de charger les tendances.",
            "Failed to load trends data.",
        ),
        "trends.polar_hrv_title" => ("VFC au repos — Polar H10", "Polar H10 Resting HRV"),
        "trends.polar_hrv_desc" => (
            "Asseyez-vous immobile, respirez normalement et portez votre Polar H10 pendant la mesure.",
            "Sit still, breathe normally, and wear your Polar H10 for the resting measurement.",
        ),
        "trends.polar_hrv_duration" => ("Durée", "Duration"),
        "trends.polar_hrv_ready" => ("Prêt", "Ready"),
        "trends.polar_hrv_measuring" => ("Mesure en cours", "Measuring"),
        "trends.polar_hrv_complete" => ("Mesure terminée", "Measurement complete"),
        "trends.polar_hrv_cancelled" => ("Mesure annulée", "Measurement cancelled"),
        "trends.polar_hrv_insufficient" => ("Données RR insuffisantes", "Not enough RR data"),
        "trends.polar_hrv_rr" => ("intervalles RR", "RR intervals"),
        "trends.polar_hrv_start" => ("Commencer la mesure", "Start measurement"),
        "trends.polar_hrv_retry" => ("Réessayer", "Try again"),
        "trends.polar_hrv_measure_again" => ("Mesurer à nouveau", "Measure again"),
        "trends.polar_hrv_saved" => ("Mesure Polar enregistrée", "Polar measurement saved"),
        "trends.polar_hrv_chart" => ("Tendance RMSSD (VFC)", "RMSSD HRV Trend"),
        "chart.no_hrv" => (
            "Aucune mesure VFC enregistrée.",
            "No HRV measurements recorded.",
        ),
        "chart.hrv_axis" => ("RMSSD (ms)", "RMSSD (ms)"),
        "chart.hrv_x_axis" => ("Date", "Date"),
        "chart.hrv_hover_hint" => (
            "Survolez un point pour voir la date et la source.",
            "Hover a point to inspect date and source.",
        ),
        "chart.hrv_source_polar" => ("Polar H10", "Polar H10"),
        "chart.hrv_source_other" => ("Garmin / autre", "Garmin / Other"),
        "finish.title" => ("Terminer et enregistrer", "Finish & Save Ride"),
        "finish.workout_title" => ("Titre de la séance", "Workout Title"),
        "finish.strava_checkbox" => ("Envoyer aussi sur Strava", "Also upload to Strava"),
        "finish.continue_btn" => ("Continuer la séance", "Continue Workout"),
        "finish.continue_route_btn" => ("Continuer sur le parcours", "Continue on Route"),
        "finish.save_upload_btn" => ("Enregistrer et téléverser", "Save & Upload"),
        "finish.saving_title" => (
            "Enregistrement et téléversement...",
            "Saving & Uploading...",
        ),
        "finish.saving_hint" => (
            "Votre fichier .FIT et vos métriques sont enregistrés localement et envoyés au nuage.",
            "Saving your .FIT file locally and uploading to PainCave Cloud.",
        ),
        "finish.save_timeout" => (
            "La passerelle locale n'a pas confirmé l'enregistrement. Vérifiez l'état de la passerelle, puis réessayez.",
            "The local trainer bridge did not confirm the save. Check the bridge status, then try again.",
        ),
        "finish.uploaded_title" => (
            "Séance enregistrée et téléversée!",
            "Ride saved and uploaded!",
        ),
        "finish.queued_title" => (
            "Enregistrée localement (en file d'envoi)",
            "Saved locally (queued for upload)",
        ),
        "finish.view_activity" => ("Voir l'activité", "View Activity"),
        "finish.retry_upload" => ("Réessayer le téléversement", "Retry Upload"),
        "activity.review_title" => ("Bilan détaillé de la séance", "Completed Activity Review"),
        "activity.click_hint" => ("Cliquer pour analyser", "Click to inspect"),
        "activity.power_zones" => ("Zones de puissance", "Power Zones"),
        "activity.hr_zones" => ("Zones de fréquence cardiaque", "Heart Rate Zones"),
        "activity.peak_power" => ("Puissances de pointe", "Peak Power"),
        "activity.intervals" => ("Intervalles structurés", "Structured Intervals"),
        "activity.laps" => ("Tours / Segments", "Laps & Splits"),
        "activity.extract_route" => ("Extraire le parcours", "Extract Route"),
        "activity.rpe_title" => ("Effort perçu (RPE)", "Perceived Effort (RPE)"),
        "activity.save_review" => ("Enregistrer RPE", "Save RPE"),
        "activity.done" => ("Enregistré", "Saved"),
        "activity.confirm_delete" => ("Confirmer la suppression", "Confirm Delete"),
        "activity.cancel" => ("Annuler", "Cancel"),
        "activity.loading" => (
            "Chargement des détails de la séance...",
            "Loading activity details...",
        ),
        "activity.power_dropouts" => ("pertes de puissance", "power dropouts"),
        "activity.hr_dropouts" => ("pertes de FC", "HR dropouts"),
        "activity.erg_smoothing" => (
            "Lissage de puissance ERG détecté sur la base",
            "KICKR ERG power smoothing detected",
        ),
        "activity.route_extracted" => ("Parcours extrait :", "Route extracted:"),
        "activity.kpi_np_avg" => ("PN / Puissance moy.", "NP / Avg Power"),
        "activity.kpi_pace_gap" => ("Allure moy. / GAP", "Avg Pace / GAP"),
        "activity.kpi_tss_if" => ("TSS / IF", "TSS / IF"),
        "activity.kpi_hr" => ("Fréquence cardiaque", "Heart Rate"),
        "activity.kpi_work_dist" => ("Travail / Distance", "Work / Distance"),
        "activity.kpi_eff_comp" => ("Efficacité / Respect", "Efficiency / Compliance"),
        "activity.target_pct" => ("cible", "target"),
        "activity.drift" => ("Dérive", "Drift"),
        "activity.telemetry_scrub" => ("Courbe d'activité 1 Hz", "1Hz Activity Telemetry Scrub"),
        "activity.interval_col" => ("Intervalle", "Interval"),
        "activity.hr_drift_col" => ("FC / Dérive", "HR / Drift"),
        "activity.pace_power_col" => ("Allure / Puissance", "Pace / Power"),
        "activity.avg_max_hr_col" => ("FC moy. / max", "Avg / Max HR"),
        "activity.ride_summary" => ("Résumé de la séance", "Ride Summary"),
        "activity.work" => ("Travail", "Work"),
        "activity.compliance" => ("Respect", "Compliance"),
        "activity.avg_hr" => ("FC moy.", "Avg HR"),
        "activity.save_rpe" => ("Enregistrer le RPE", "Save RPE"),
        "activity.save_rpe_upload" => ("Enregistrer le RPE et envoyer", "Save RPE & Upload"),
        "activity.upload_strava" => ("Envoyer sur Strava", "Upload to Strava"),
        "activity.source_bridge" => ("Base locale", "Indoor Bridge"),
        "activity.source_sync" => ("Synchro externe", "External Sync"),
        "activity.source_fit" => ("Import .FIT", ".FIT Upload"),
        "activity.source_manual" => ("Manuel", "Manual"),
        "activity.source_other" => ("Activité", "Activity"),
        "chart.hover_hint" => (
            "Survolez le graphique pour inspecter les valeurs · Cliquez pour figer",
            "Hover chart to inspect exact values · Click to pin",
        ),
        "chart.range_hint" => (
            "Glisser pour mesurer une plage · Survol/Clic pour inspecter",
            "Drag to measure a range · Hover/Click to inspect",
        ),
        "chart.week_short" => ("sem", "wk"),
        "chart.avg_short" => ("moy.", "avg"),
        "chart.mmp_42_short" => ("42 j", "42d"),
        "chart.mmp_90_short" => ("90 j", "90d"),
        "chart.unpin" => ("Défiger", "Unpin"),
        "chart.no_pmc" => (
            "Aucune donnée CTL/ATL pour l'instant.",
            "No PMC history yet.",
        ),
        "chart.ctl_legend" => ("CTL (Forme)", "CTL (Fitness)"),
        "chart.atl_legend" => ("ATL (Fatigue)", "ATL (Fatigue)"),
        "chart.tsb_legend" => ("TSB (Fraîcheur)", "TSB (Form)"),
        "chart.ramp" => ("Progression", "Ramp"),
        "chart.latest" => ("Dernier", "Latest"),
        "chart.no_mmp" => ("Aucune courbe MMP encore.", "No MMP curve points yet."),
        "chart.no_biometrics" => (
            "Aucune donnée biométrique disponible.",
            "No biometrics available yet.",
        ),
        "chart.mmp_42d" => ("Pointe 42 j", "42d Peak Power"),
        "chart.mmp_90d" => ("Meilleur 90 j", "90d Best"),
        "chart.peak" => ("Sommet :", "Peak:"),
        "chart.no_weekly" => (
            "Aucune donnée hebdomadaire encore.",
            "No weekly rollup data yet.",
        ),
        "chart.hours" => ("Heures", "Hours"),
        "chart.week" => ("Semaine", "Week"),
        "chart.activities" => ("séances", "activities"),
        "chart.no_timeseries" => (
            "Aucune série temporelle disponible pour cette activité.",
            "No sampled timeseries available for this activity.",
        ),
        "map.no_location" => (
            "Aucune donnée de position disponible.",
            "No location data available.",
        ),
        "chart.power_w" => ("Puissance (W)", "Power (W)"),
        "chart.hr_bpm" => ("FC (bpm)", "HR (bpm)"),
        "chart.route_unavailable" => (
            "Profil d'élévation indisponible.",
            "Route profile unavailable.",
        ),
        "chart.elev" => ("Alt.", "Elev"),
        "chart.grade" => ("pente", "grade"),
        "chart.route_hover_hint" => (
            "Survolez le profil d'élévation pour suivre distance, pente et GPS",
            "Hover elevation profile to track distance, grade & GPS position",
        ),
        "chart.form_fresh" => ("Frais", "Fresh"),
        "chart.form_optimal" => ("Optimal", "Optimal"),
        "chart.form_productive" => ("Productif", "Productive"),
        "chart.form_overreaching" => ("Surcharge", "Overreaching"),
        "chart.zone_p1" => ("Z1 Récupération", "Z1 Recovery"),
        "chart.zone_p2" => ("Z2 Endurance", "Z2 Endurance"),
        "chart.zone_p3" => ("Z3 Tempo", "Z3 Tempo"),
        "chart.zone_p4" => ("Z4 Seuil", "Z4 Threshold"),
        "chart.zone_p5" => ("Z5 VO2max", "Z5 VO2max"),
        "chart.zone_p6" => ("Z6 Anaérobie", "Z6 Anaerobic"),
        "chart.zone_p7" => ("Z7 Sprint", "Z7 Sprint"),
        "chart.zone_h1" => ("Z1 Facile", "Z1 Easy"),
        "chart.zone_h2" => ("Z2 Aérobie", "Z2 Aerobic"),
        "chart.zone_h3" => ("Z3 Tempo", "Z3 Tempo"),
        "chart.zone_h4" => ("Z4 Seuil", "Z4 Threshold"),
        "chart.zone_h5" => ("Z5 VO2max", "Z5 VO2max"),
        "ride.up_next" => ("Ensuite", "Up Next"),
        "ride.free_ride" => ("Sortie libre", "Free Ride"),
        "ride.tools" => ("Outils", "Tools"),
        "ride.trainer_ready" => ("Base prête", "Trainer Ready"),
        "ride.trainer_waiting" => ("Base en attente", "Trainer Waiting"),
        "ride.hr_connected" => ("FC connectée", "HR Connected"),
        "ride.hr_waiting" => ("FC en attente", "HR Waiting"),
        "ride.scan_sensors" => ("Rechercher capteurs", "Scan Sensors"),
        "ride.audio_on" => ("Son : Activé (M)", "Audio: On (M)"),
        "ride.audio_muted" => ("Son : Muet (M)", "Audio: Muted (M)"),
        "ride.auto_paused" => ("Pause automatique", "Auto-Paused"),
        "ride.auto_paused_hint" => (
            "Pédalez ou appuyez sur Espace pour reprendre.",
            "Start pedaling or press Space to resume.",
        ),
        "ride.step_counter" => ("Étape", "Step"),
        "ride.ready" => ("Prêt", "Ready"),
        "ride.cadence_spin_up" => ("Accélérez", "Spin faster"),
        "ride.cadence_ease" => ("Ralentissez", "Slow cadence"),
        "ride.cadence_on_target" => ("Dans la cible", "On target"),
        "ride.power_3s" => ("Puissance (3 s)", "Power (3s)"),
        "ride.watts_per_kg" => ("Watts par kg", "Watts per kg"),
        "ride.target_label" => ("Cible :", "Target:"),
        "ride.grade_label" => ("Pente :", "Grade:"),
        "ride.elapsed" => ("Écoulé", "Elapsed"),
        "ride.pause_btn" => ("Pause (Espace)", "Pause (Space)"),
        "ride.resume_btn" => ("Reprendre (Espace)", "Resume (Space)"),
        "ride.start_btn" => ("Démarrer (Espace)", "Start (Space)"),
        "ride.prev_btn" => ("Préc.", "Prev"),
        "ride.skip_btn" => ("Passer (→)", "Skip (→)"),
        "ride.stop_save_btn" => ("Terminer et sauver", "Finish & Save"),
        "ride.discard_btn" => ("Rejeter", "Discard"),
        "ride.set_erg" => ("Régler ERG (W)", "Set ERG (W)"),
        "ride.set_slope" => ("Régler pente (%)", "Set Slope (%)"),
        "ride.set_resistance" => ("Régler résistance (%)", "Set Resistance (%)"),
        "ride.return_auto" => ("Revenir au mode auto", "Return to Auto"),
        "ride.fullscreen" => ("Plein écran (F)", "Fullscreen (F)"),
        "ride.exit_fullscreen" => ("Quitter plein écran (F)", "Exit Fullscreen (F)"),
        "ride.shortcuts_hint" => (
            "Raccourcis : Espace Pause/Reprendre · ↑/↓ Biais/Pente · → Passer · M Muet · F/Échap Plein écran",
            "Shortcuts: Space Pause/Resume · ↑/↓ Bias/Grade · → Skip · M Mute · F/Esc Fullscreen",
        ),
        "ride.quick_load_title" => ("Lancement rapide", "Quick Load"),
        "ride.load_today" => ("Charger la séance du jour :", "Load Today's Workout:"),
        "ride.select_workout" => ("Choisir un entraînement", "Pick workout"),
        "ride.select_route" => ("Choisir un parcours (SIM)", "Pick route (SIM)"),
        "ride.completed_banner" => (
            "Séance terminée! Continuez sur le parcours, ajoutez 5 min de retour au calme ou enregistrez.",
            "Workout complete! Continue on the route, add a 5-min cooldown, or finish & save.",
        ),
        "ride.continue_route" => ("Continuer sur le parcours", "Continue on Route"),
        "ride.cooldown_5m" => ("+5 min calme", "+5m Cooldown"),
        "ride.pending_uploads_banner" => ("Séance(s) en attente d'envoi :", "Pending upload(s):"),
        "ride.retry_upload" => ("Réessayer l'envoi", "Retry Upload"),
        "ride.active_ride_guard" => (
            "Terminez ou rejetez la séance active avant d'en charger une autre.",
            "Finish or discard the current ride before loading another workout or route.",
        ),
        "ride.state_running" => ("En cours", "Running"),
        "ride.state_paused" => ("En pause", "Paused"),
        "ride.state_completed" => ("Terminé", "Completed"),
        "ride.state_armed" => ("Prêt", "Armed"),
        "ride.chart_empty_prompt" => (
            "Prêt — démarrez pour suivre la puissance et la FC en temps réel.",
            "Ready — start riding to plot live power & heart rate telemetry.",
        ),
        "ride.load_default_route" => ("Parcours par défaut", "Default Route"),
        "ride.mode_erg" => ("ERG", "ERG"),
        "ride.mode_sim" => ("SIM", "SIM"),
        "ride.mode_res" => ("RES", "RES"),
        "ride.difficulty_short" => ("Difficulté", "Difficulty"),
        "ride.lap_loop_badge" => ("Boucle", "Loop"),
        "routes.loop_label" => ("Boucle", "Loop"),
        "routes.point_to_point" => ("Point à point", "Point-to-point"),
        "routes.ascent_label" => ("D+ :", "Ascent:"),
        "routes.max_grade_label" => ("Pente max :", "Max grade:"),
        "routes.default_badge" => ("Défaut", "Default"),
        "routes.set_default" => ("Définir par défaut", "Set as Default"),
        "routes.default_updated" => ("Parcours par défaut mis à jour :", "Default route updated:"),
        "routes.edit_btn" => ("Modifier / Découper", "Edit / Trim Route"),
        "routes.trim_start" => ("Début (couper)", "Trim Start"),
        "routes.trim_end" => ("Fin (couper)", "Trim End"),
        "routes.loop_route_toggle" => (
            "Parcours en boucle (tours continus)",
            "Loop route (continuous laps)",
        ),
        "routes.reset_trim" => ("Réinitialiser", "Reset Trim"),
        "routes.duplicate_btn" => ("Dupliquer", "Duplicate"),
        "routes.save_edit" => ("Enregistrer", "Save Changes"),
        "routes.save_as_copy" => ("Enregistrer une copie", "Save as Copy"),
        "routes.edited_saved" => ("Parcours mis à jour :", "Route updated:"),
        "routes.copied_saved" => ("Copie du parcours créée :", "Route copy saved:"),
        "routes.trim_hint" => (
            "Utilisez les curseurs ou glissez sur le profil d'élévation pour découper.",
            "Use sliders or drag across the elevation profile to trim start & end.",
        ),
        "routes.title" => ("Parcours et ascensions GPX", "Routes & GPX Climbs"),
        "routes.subtitle" => (
            "Simulez les pentes de parcours GPX ou associez le relief à une séance ERG structurée.",
            "Ride GPX routes in SIM mode or pair terrain visualization with an ERG structured workout.",
        ),
        "routes.upload_gpx" => ("Importer un parcours .GPX", "Upload .GPX Route"),
        "routes.uploaded_gpx" => ("Parcours GPX importé :", "Uploaded GPX:"),
        "routes.select_route_first" => ("Sélectionnez d'abord un parcours", "Select a route first"),
        "routes.select_erg_workout" => (
            "Choisissez un entraînement vélo pour ERG + Parcours",
            "Select a cycling workout for ERG + Route",
        ),
        "routes.available_routes" => ("Parcours disponibles", "Available Routes"),
        "routes.routes_count" => ("parcours", "routes"),
        "routes.search_placeholder" => ("Rechercher un parcours...", "Search routes..."),
        "routes.no_matches" => ("Aucun parcours correspondant.", "No matching routes."),
        "routes.preset" => ("Préréglé", "Preset"),
        "routes.trainer_mode" => ("Mode de la base", "Trainer Mode"),
        "routes.mode_sim" => ("Simulation de pente (SIM)", "SIM Grade Simulation"),
        "routes.mode_erg_route" => (
            "Entraînement ERG + Profil visuel",
            "ERG Workout + Route Visual",
        ),
        "routes.trainer_difficulty" => ("Difficulté de pente :", "Trainer Difficulty:"),
        "routes.erg_workout" => ("Entraînement ERG structuré", "Structured ERG Workout"),
        "routes.load_and_ride" => ("Charger sur la base et rouler", "Load onto Trainer & Ride"),
        "routes.select_prompt" => (
            "Sélectionnez un parcours pour afficher son profil d'élévation.",
            "Select a route to inspect its elevation profile.",
        ),
        "routes.close_editor" => ("Masquer les parcours", "Hide Routes"),
        "trainer.routes_editor" => ("Parcours & Éditeur", "Routes & Editor"),
        "trainer.bridge_offline_hint" => (
            "Passerelle locale déconnectée — configurez l'adresse WebSocket.",
            "Local trainer bridge offline — configure WebSocket connection.",
        ),
        "trainer.configure_bridge" => ("Configurer la passerelle", "Configure Bridge"),
        "filters.type_all" => ("Tous types", "All Types"),
        "filters.cat_recovery" => ("Récupération", "Recovery"),
        "filters.cat_endurance" => ("Endurance Z2", "Endurance"),
        "filters.cat_tempo" => ("Tempo", "Tempo"),
        "filters.cat_sweet_spot" => ("Sweet Spot", "Sweet Spot"),
        "filters.cat_threshold" => ("Seuil", "Threshold"),
        "filters.cat_vo2max" => ("VO2max", "VO2max"),
        "filters.cat_anaerobic" => ("Anaérobie", "Anaerobic"),
        "filters.cat_sprint" => ("Sprint", "Sprint"),
        "filters.cat_strength" => ("Force / Mobilité", "Strength / Mobility"),
        "filters.cat_custom" => ("Personnalisé", "Custom"),
        "filters.len_all" => ("Toute durée", "Any Length"),
        "filters.len_short" => ("≤ 30 min", "≤ 30 min"),
        "filters.len_medium" => ("30 – 60 min", "30 – 60 min"),
        "filters.len_long" => ("60 – 90 min", "60 – 90 min"),
        "filters.len_extralong" => ("> 90 min", "> 90 min"),
        "filters.int_all" => ("Toute intensité", "Any Intensity"),
        "filters.int_easy" => ("Facile (IF < 0.72)", "Easy (IF < 0.72)"),
        "filters.int_moderate" => ("Modéré (0.72–0.85)", "Moderate (0.72–0.85)"),
        "filters.int_hard" => ("Soutenu (0.85–0.96)", "Hard (0.85–0.96)"),
        "filters.int_very_hard" => ("Très dur (≥ 0.96)", "Very Hard (≥ 0.96)"),
        "filters.sort_recent" => ("Tri : Récents", "Sort: Recent"),
        "filters.sort_duration_asc" => ("Tri : Durée ↑", "Sort: Shortest"),
        "filters.sort_duration_desc" => ("Tri : Durée ↓", "Sort: Longest"),
        "filters.sort_tss_desc" => ("Tri : TSS ↓", "Sort: Highest TSS"),
        "filters.sort_intensity_desc" => ("Tri : Intensité ↓", "Sort: Hardest"),
        "filters.sort_name_asc" => ("Tri : Nom (A–Z)", "Sort: Name (A–Z)"),
        "filters.results_suffix" => ("séances", "workouts"),
        "bridge.desc" => (
            "Configurez la connexion WebSocket vers votre service trainer-bridge local.",
            "Configure the WebSocket connection to your local trainer-bridge daemon running on your workout computer.",
        ),
        "bridge.presets" => ("Préréglages :", "Presets:"),
        "bridge.preset_ble" => ("Base BLE (:8765)", "BLE Trainer (:8765)"),
        "bridge.preset_mock" => ("Simulateur (:18765)", "Mock Simulator (:18765)"),
        "bridge.connect" => ("Connecter", "Connect Bridge"),
        "bridge.reconnect" => ("Reconnecter", "Reconnect"),
        "bridge.diagnostics" => ("Diagnostics de la passerelle", "Bridge Diagnostics"),
        "bridge.status_label" => ("Statut :", "Status:"),
        "bridge.connected" => ("Connectée", "Connected"),
        "bridge.disconnected" => ("Déconnectée", "Disconnected"),
        "bridge.transport_label" => ("Transport :", "Transport:"),
        "bridge.pending_uploads" => ("Envois en attente :", "Pending queued uploads:"),
        "settings.title" => ("Réglages et connexions", "Settings & Integrations"),
        "settings.profile_title" => ("Profil d'athlète", "Athlete Profile"),
        "settings.language" => ("Langue", "Language"),
        "settings.display_name" => ("Nom affiché", "Display Name"),
        "settings.timezone" => ("Fuseau horaire", "Timezone"),
        "settings.units" => ("Unités", "Units"),
        "settings.units_metric" => ("Métrique (km, kg)", "Metric (km, kg)"),
        "settings.units_imperial" => ("Impérial (mi, lb)", "Imperial (mi, lb)"),
        "settings.save_profile" => ("Enregistrer le profil", "Save Profile"),
        "settings.profile_synced" => ("Profil à jour", "Profile up to date"),
        "settings.units_saved" => ("Unités mises à jour.", "Units updated and saved."),
        "settings.hrmax_col" => ("FC max", "Max HR"),
        "settings.profile_saved" => ("Profil enregistré", "Profile saved"),
        "settings.mcp_desc" => (
            "Connectez votre assistant IA distant à ce point d'accès via OAuth ou un jeton MCP ci-dessous.",
            "Connect your remote AI assistant to this endpoint using OAuth or an MCP token below.",
        ),
        "settings.mcp_copied" => ("URL MCP copiée", "MCP URL copied"),
        "settings.thresholds_title" => (
            "Seuils physiologiques",
            "Athlete Thresholds (Dated Snapshot)",
        ),
        "settings.effective_date" => ("Date d'entrée", "Effective Date"),
        "settings.ftp_w" => ("FTP (W)", "FTP (W)"),
        "settings.run_pace" => ("Allure seuil course (s/km)", "Run Pace (s/km)"),
        "settings.run_pace_imperial" => ("Allure seuil course (s/mi)", "Run Pace (s/mi)"),
        "settings.lthr_hrmax" => ("FC seuil / FC max", "LTHR / HRmax"),
        "settings.weight_kg" => ("Poids (kg)", "Weight (kg)"),
        "settings.weight_lb" => ("Poids (lb)", "Weight (lb)"),
        "settings.threshold_notes_ph" => (
            "Contexte du test (optionnel)...",
            "Test context (optional)...",
        ),
        "settings.effective_col" => ("Entrée", "Effective"),
        "settings.save_thresholds" => ("Enregistrer les seuils", "Save Threshold Snapshot"),
        "settings.threshold_deleted" => ("Instantané supprimé", "Threshold snapshot deleted"),
        "settings.blocks_title" => (
            "Blocs et objectifs d'entraînement",
            "Training Blocks & Goals",
        ),
        "settings.block_name_ph" => ("Nom du bloc (ex. Base 1)", "Block name (e.g. Base 1)"),
        "settings.hours_wk_ph" => ("Heures/sem.", "Hours/wk"),
        "settings.add_block" => ("+ Ajouter le bloc", "+ Add Block"),
        "settings.strava_desc" => (
            "Envoi automatique sortant des séances intérieures complétées en format .FIT.",
            "Outbound auto-upload for completed indoor rides as .FIT activities.",
        ),
        "settings.reconnect_strava" => ("Reconnecter Strava", "Reconnect Strava"),
        "settings.connect_strava" => ("Connecter Strava", "Connect Strava"),
        "settings.strava_unconfigured" => (
            "Identifiants Strava non configurés sur le serveur.",
            "Strava app credentials not configured on server.",
        ),
        "settings.garmin_title" => (
            "Garmin Connect (API personnelle)",
            "Garmin Connect Personal API",
        ),
        "settings.garmin_desc" => (
            "Synchronise automatiquement vos sorties course/vélo/musculation, fichiers .fit, VFC nocturne, sommeil, FC au repos et Body Battery chaque heure. Générez votre clé dans Garmin Connect Web → Paramètres du compte → Clé API personnelle.",
            "Auto-ingests Garmin runs, rides, .fit splits, overnight HRV, sleep, resting HR, and Body Battery hourly. Generate your key in Garmin Connect Web → Account Settings → Personal API Key.",
        ),
        "settings.garmin_key_ph" => ("Clé API personnelle Garmin", "Garmin Personal API Key"),
        "settings.garmin_synced" => ("Garmin synchronisé :", "Garmin synced:"),
        "settings.garmin_disconnected" => ("Garmin déconnecté", "Garmin disconnected"),
        "settings.confirm_disconnect" => ("Confirmer la déconnexion?", "Confirm Disconnect?"),
        "settings.connected" => ("Connecté", "Connected"),
        "settings.not_connected" => ("Non connecté", "Not connected"),
        "settings.connect" => ("Connecter", "Connect"),
        "settings.sync_now" => ("Synchroniser (7 j)", "Sync Now"),
        "settings.disconnect" => ("Déconnecter", "Disconnect"),
        "settings.garmin_backfill_title" => (
            "Importer l'historique Garmin (plage de dates)",
            "Import Historical Garmin Data (Date Range)",
        ),
        "settings.garmin_backfill_desc" => (
            "Importe automatiquement vos activités passées, fichiers .fit et biométrie par blocs de 7 jours (sans doublons).",
            "Pulls past activities, .fit files, and biometrics in safe 7-day chunks (idempotent, duplicate-safe).",
        ),
        "settings.from" => ("Du", "From"),
        "settings.to" => ("Au", "To"),
        "settings.import_range" => ("Importer la période", "Import Range"),
        "settings.cancel_import" => ("Arrêter", "Stop"),
        "settings.backfill_complete" => ("Importation terminée :", "Backfill complete:"),
        "settings.tokens_title" => (
            "Jetons personnels (Importation archive / MCP / Passerelle)",
            "Personal Tokens (Archive Importer / MCP / Bridge)",
        ),
        "settings.tokens_desc" => (
            "Créez un jeton personnel pour importer vos archives Strava/Garmin en lot via la ligne de commande ou connecter un client MCP.",
            "Mint a personal token to run bulk Strava/Garmin ZIP imports via CLI or authenticate a personal MCP/bridge client.",
        ),
        "settings.token_label_ph" => ("Libellé du jeton", "Token label"),
        "settings.scope_importer" => (
            "importer (importation ZIP en lot CLI)",
            "importer (bulk ZIP archive CLI)",
        ),
        "settings.scope_mcp" => ("mcp (assistant IA distant)", "mcp (AI assistant bearer)"),
        "settings.scope_bridge" => (
            "bridge (passerelle d'entraînement locale)",
            "bridge (local trainer daemon)",
        ),
        "settings.create_token" => ("Créer le jeton", "Create Token"),
        "settings.revoke" => ("Révoquer", "Revoke"),
        "settings.confirm_revoke" => ("Confirmer?", "Confirm?"),
        "settings.account_title" => ("Compte et sécurité", "Account & Security"),
        "settings.sign_out" => ("Se déconnecter", "Sign Out"),
        "settings.mcp_title" => (
            "Connecteur IA distant (Remote MCP)",
            "Remote MCP — Planning & Analysis",
        ),
        "settings.memory_title" => ("Mémoire IA", "AI Memory"),
        "settings.memory_hint" => (
            "Repères durables que votre assistant utilise pour personnaliser les conseils.",
            "Durable context your assistant uses to personalize guidance.",
        ),
        "settings.memory_empty" => ("Aucun repère actif.", "No active memory items."),
        "settings.memory_archive" => ("Archiver", "Archive"),
        "auth.sign_in" => ("Se connecter", "Sign In"),
        "auth.create_owner" => ("Créer le compte principal", "Create Owner Account"),
        "auth.owner_setup" => ("Configuration initiale", "Owner Setup"),
        "auth.single_owner_locked" => ("Accès privé", "Single-Owner Locked"),
        "auth.subtitle_signin" => (
            "Connectez-vous à votre plateforme privée de santé et d'entraînement.",
            "Sign in to your private health and training instance.",
        ),
        "auth.subtitle_setup" => (
            "Créez le compte principal pour activer cette instance.",
            "Claim this self-hosted instance by creating the single owner account.",
        ),
        "auth.subtitle_owner" => (
            "Créez le compte principal de cette instance privée avec Google.",
            "Claim this private instance with Google to set up the owner account.",
        ),
        "auth.not_configured" => (
            "L'authentification OAuth Google n'est pas encore configurée sur ce serveur.",
            "Google OAuth sign-in is not yet configured on this server.",
        ),
        "auth.google_unavailable" => (
            "La connexion avec Google est temporairement indisponible.",
            "Google Sign-In is currently unavailable.",
        ),
        "auth.redirecting_google" => ("Redirection vers Google...", "Redirecting to Google..."),
        "auth.continue_google" => ("Continuer avec Google", "Continue with Google"),
        "auth.continue_local" => ("Continuer en aperçu local", "Continue in Local Preview"),
        "auth.local_preview_hint" => (
            "Cette instance locale est prête. Aucun compte Google n'est nécessaire.",
            "This local instance is ready. No Google account is required.",
        ),
        "auth.please_wait" => ("Un instant...", "Please wait..."),
        "bridge.ws_unavailable" => (
            "WebSocket indisponible pour le pont local",
            "WebSocket unavailable for local bridge",
        ),
        "bridge.conn_error" => (
            "Erreur de connexion au pont local",
            "Local bridge connection error",
        ),
        "aria.hrv_chart" => ("Graphique VFC", "HRV chart"),
        "aria.pmc_chart" => (
            "Graphique de charge d'entraînement (PMC)",
            "Performance Management Chart (PMC)",
        ),
        "aria.mmp_chart" => (
            "Courbe de puissance maximale moyenne (MMP)",
            "Mean Maximal Power (MMP) curve",
        ),
        "aria.timeseries_chart" => (
            "Graphique chronologique de la sortie",
            "Ride time-series chart",
        ),
        "aria.workout_chart" => (
            "Profil d'intensité de l'entraînement",
            "Workout intensity profile",
        ),
        "aria.elevation_profile" => ("Profil d'élévation du parcours", "Route elevation profile"),
        "aria.gps_route_map" => ("Carte GPS du parcours", "GPS route map"),
        "finish.retry_send_failed" => (
            "Impossible de renvoyer la commande au pont local.",
            "Unable to resend command to local bridge.",
        ),
        "mode.slope" => ("Pente", "Slope"),
        "mode.free" => ("Libre", "Free"),
        "mode.resistance" => ("Résistance", "Resistance"),
        "map.unavailable" => (
            "Carte indisponible pour ce parcours.",
            "Map unavailable for this route.",
        ),
        "calendar.unknown_template" => ("Modèle introuvable.", "Unknown template."),
        "measurements.stream_hr" => ("FC", "HR"),
        "activity.outdoor_run" => ("Course extérieure", "Outdoor Run"),
        "activity.outdoor_strength" => ("Séance de musculation", "Strength Session"),
        "activity.outdoor_mobility" => ("Séance de mobilité", "Mobility Session"),
        "activity.outdoor_ride" => ("Sortie extérieure", "Outdoor Ride"),
        "overview.lthr" => ("FCL", "LTHR"),
        "settings.token_default_label" => ("Pont maison", "Home Bridge"),
        "settings.block_event_ph" => (
            "Événement cible (ex. Gran Fondo)",
            "Target event (e.g. Gran Fondo)",
        ),
        "note.cat_goal" => ("Objectif", "Goal"),
        "note.cat_injury" => ("Blessure", "Injury"),
        "note.cat_schedule" => ("Horaire", "Schedule"),
        "note.cat_preference" => ("Préférence", "Preference"),
        "note.cat_equipment" => ("Équipement", "Equipment"),
        "note.cat_health" => ("Santé", "Health"),
        "note.cat_training" => ("Entraînement", "Training"),
        "note.cat_recovery" => ("Récupération", "Recovery"),
        "note.cat_general" => ("Général", "General"),
        "workouts.editor_err_missing" => (
            "L'intervalle sélectionné n'existe plus.",
            "Selected interval no longer exists.",
        ),
        "workouts.editor_err_steady_mode" => (
            "Le mode cible de l'étape constante est invalide.",
            "The steady-step target mode is invalid.",
        ),
        "workouts.editor_err_ftp_range" => (
            "La cible FTP doit être comprise entre 1 % et 300 %.",
            "FTP target must be between 1% and 300%.",
        ),
        "workouts.editor_err_watts_range" => (
            "La puissance cible doit être comprise entre 1 et 2500 watts.",
            "Target power must be between 1 and 2500 watts.",
        ),
        "workouts.editor_err_ramp_mode" => (
            "Le mode cible de la rampe est invalide.",
            "The ramp-step target mode is invalid.",
        ),
        "workouts.editor_err_ramp_ftp_range" => (
            "Les cibles FTP de la rampe doivent être comprises entre 1 % et 300 %.",
            "Ramp FTP targets must be between 1% and 300%.",
        ),
        "workouts.editor_err_ramp_watts_range" => (
            "Les puissances cibles de la rampe doivent être comprises entre 1 et 2500 watts.",
            "Ramp power targets must be between 1 and 2500 watts.",
        ),
        "workouts.editor_err_slope_mode" => (
            "Le mode cible de pente est invalide.",
            "The slope-step target mode is invalid.",
        ),
        "workouts.editor_err_grade_range" => (
            "La pente doit être comprise entre -10 % et 20 %.",
            "Grade must be between -10% and 20%.",
        ),
        "workouts.editor_err_free_mode" => (
            "Le mode cible de sortie libre est invalide.",
            "The free-ride target mode is invalid.",
        ),
        "workouts.editor_err_resistance_range" => (
            "La résistance doit être comprise entre 0 % et 100 %.",
            "Resistance must be between 0% and 100%.",
        ),
        "workouts.editor_err_repeat_missing" => (
            "L'intervalle répété sélectionné n'existe plus.",
            "Selected repeat interval no longer exists.",
        ),
        "workouts.editor_err_repeat_invalid" => (
            "L'intervalle répété sélectionné est invalide.",
            "Selected repeat interval is invalid.",
        ),
        _ => return "?",
    };
    match locale {
        Locale::FrCa => pair.0,
        Locale::En => pair.1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn collect_rs_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_rs_files(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    fn extract_tr_literal_keys(src: &str) -> Vec<String> {
        let mut keys = Vec::new();
        let bytes = src.as_bytes();
        for (i, _) in src.match_indices("tr(") {
            let is_boundary =
                i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            if !is_boundary {
                continue;
            }
            let rest = &src[i + 3..];
            if let Some(comma_idx) = rest.find(',') {
                let after_comma = rest[comma_idx + 1..].trim_start();
                if let Some(quoted) = after_comma.strip_prefix('"')
                    && let Some(end_q) = quoted.find('"')
                {
                    keys.push(quoted[..end_q].to_owned());
                }
            }
        }
        keys
    }

    #[test]
    fn defaults_to_quebec_french_and_translates_keys() {
        assert_eq!(Locale::default(), Locale::FrCa);
        assert_eq!(tr(Locale::FrCa, "nav.overview"), "Aperçu");
        assert_eq!(tr(Locale::En, "nav.overview"), "Overview");
        assert_eq!(tr(Locale::FrCa, "nav.routes"), "Parcours");
        assert_eq!(tr_sport(Locale::FrCa, "cycling"), "Vélo");
        assert_eq!(tr_status(Locale::FrCa, "planned"), "Planifiée");
        assert!(
            !tr(Locale::FrCa, "settings.title")
                .to_ascii_lowercase()
                .contains("hub")
        );
        assert!(
            !tr(Locale::En, "overview.title")
                .to_ascii_lowercase()
                .contains("hub")
        );
    }

    #[test]
    fn i18n_has_zero_missing_keys_across_web_sources() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        collect_rs_files(&manifest_dir.join("src"), &mut files);
        assert!(!files.is_empty());

        let mut checked = 0_usize;
        for file in files {
            let Ok(content) = fs::read_to_string(&file) else {
                continue;
            };
            for key in extract_tr_literal_keys(&content) {
                checked += 1;
                assert_ne!(
                    tr(Locale::FrCa, &key),
                    "?",
                    "Missing fr-CA translation for key '{key}' in {}",
                    file.display()
                );
                assert_ne!(
                    tr(Locale::En, &key),
                    "?",
                    "Missing en translation for key '{key}' in {}",
                    file.display()
                );
            }
        }
        assert!(checked > 20);
    }
}
