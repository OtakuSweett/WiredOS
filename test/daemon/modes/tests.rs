//! Tests del modelo snapshot/mask de restauración de modos (FASE 1:
//! Modo IA / Gaming). Cubren las funciones puras de decisión; el IO real
//! (Hyprland IPC) se verifica en vivo con `hyprctl getoption`.

use serde_json::{Value, json};

// ---- extract_option_value ----

#[test]
fn extract_option_reads_typed_fields() {
    assert_eq!(
        super::extract_option_value(
            &json!({"option": "animations:enabled", "bool": false, "set": true})
        ),
        Some(json!(false))
    );
    assert_eq!(
        super::extract_option_value(
            &json!({"option": "decoration:rounding", "int": 16, "set": true})
        ),
        Some(json!(16))
    );
    assert_eq!(
        super::extract_option_value(
            &json!({"option": "decoration:active_opacity", "float": 0.92, "set": true})
        ),
        Some(json!(0.92))
    );
    assert_eq!(
        super::extract_option_value(
            &json!({"option": "general:layout", "str": "dwindle", "set": true})
        ),
        Some(json!("dwindle"))
    );
    assert_eq!(
        super::extract_option_value(&json!({"option": "x", "set": true})),
        None
    );
    assert_eq!(super::extract_option_value(&Value::Null), None);
}

#[test]
fn extract_option_css_gaps_uniform_becomes_int() {
    // Hyprland ≥0.57 devuelve gaps como css "a b c d".
    assert_eq!(
        super::extract_option_value(&json!({"css": "2 2 2 2"})),
        Some(json!(2))
    );
    assert_eq!(
        super::extract_option_value(&json!({"css": "4 4 4 4"})),
        Some(json!(4))
    );
}

#[test]
fn extract_option_css_non_uniform_keeps_string() {
    assert_eq!(
        super::extract_option_value(&json!({"css": "2 4 2 4"})),
        Some(json!("2 4 2 4"))
    );
    // Css no numérico → se conserva crudo.
    assert_eq!(
        super::extract_option_value(&json!({"css": "auto auto auto auto"})),
        Some(json!("auto auto auto auto"))
    );
}

// ---- insert_option_path ----

#[test]
fn insert_option_path_nests_colon_segments() {
    let mut root = serde_json::Map::new();
    super::insert_option_path(&mut root, "animations:enabled", json!(false));
    super::insert_option_path(&mut root, "decoration:blur:enabled", json!(true));
    super::insert_option_path(&mut root, "decoration:rounding", json!(16));
    super::insert_option_path(&mut root, "general:gaps_in", json!(2));

    let tree = Value::Object(root);
    assert_eq!(tree["animations"]["enabled"], json!(false));
    assert_eq!(tree["decoration"]["blur"]["enabled"], json!(true));
    assert_eq!(tree["decoration"]["rounding"], json!(16));
    assert_eq!(tree["general"]["gaps_in"], json!(2));
    // Sin segmentos → no-op.
    super::insert_option_path(&mut serde_json::Map::new(), "", json!(1));
}

// ---- build_snapshot_restore_lua ----

#[test]
fn snapshot_restore_lua_renders_hl_config() {
    let tree = json!({
        "animations": { "enabled": true },
        "decoration": { "blur": { "enabled": false }, "rounding": 14 },
        "general": { "gaps_in": 4 },
    });
    let lua = super::build_snapshot_restore_lua(&tree);
    assert!(lua.starts_with("hl.config({"));
    assert!(lua.contains("animations = {enabled = true}"));
    assert!(lua.contains("blur = {enabled = false}"));
    assert!(lua.contains("rounding = 14"));
    assert!(lua.contains("gaps_in = 4"));
}

// ---- mode_restore_plan: matriz de transiciones ----

#[test]
fn restore_plan_without_snapshot_or_modes_is_empty() {
    assert!(super::mode_restore_plan(None, false, false).is_empty());
}

#[test]
fn restore_plan_restores_pristine_when_no_mode_remains() {
    let pristine = json!({"animations": {"enabled": true}});
    let plan = super::mode_restore_plan(Some(&pristine), false, false);
    assert_eq!(plan.len(), 1);
    assert!(plan[0].contains("animations = {enabled = true}"));
}

#[test]
fn restore_plan_reapplies_remaining_modes_in_fixed_order() {
    let pristine = json!({"animations": {"enabled": true}});
    // Solo IA activa tras el cambio.
    let plan = super::mode_restore_plan(Some(&pristine), true, false);
    assert_eq!(plan.len(), 2);
    assert_eq!(plan[1], super::hypr_ipc::build_ai_mode_lua());
    // Solo Gaming activo.
    let plan = super::mode_restore_plan(Some(&pristine), false, true);
    assert_eq!(plan.len(), 2);
    assert_eq!(plan[1], super::hypr_ipc::build_gamemode_lua());
    // Ambos activos → orden fijo IA → Gaming.
    let plan = super::mode_restore_plan(Some(&pristine), true, true);
    assert_eq!(plan.len(), 3);
    assert_eq!(plan[1], super::hypr_ipc::build_ai_mode_lua());
    assert_eq!(plan[2], super::hypr_ipc::build_gamemode_lua());
}

#[test]
fn restore_plan_without_pristine_only_reapplies_modes() {
    // Sin snapshot (p.ej. captura fallida) pero con modos activos: solo
    // re-aplicación, sin restauración.
    let plan = super::mode_restore_plan(None, true, true);
    assert_eq!(plan.len(), 2);
    assert_eq!(plan[0], super::hypr_ipc::build_ai_mode_lua());
    assert_eq!(plan[1], super::hypr_ipc::build_gamemode_lua());
}

// ---- Secuencias de activación/desactivación (semántica mask) ----

/// Simula las banderas de un ciclo de modos y verifica que el plan resultante
/// deja el compositor en el estado pristine cuando ningún modo queda activo,
/// sin importar el orden de activación/desactivación.
#[test]
fn ai_then_gaming_sequence_restores_original_state() {
    let pristine = json!({"animations": {"enabled": true}, "general": {"gaps_in": 4}});
    // Secuencia IA on → Gaming on → Gaming off → IA off. Las banderas se
    // guardan ANTES del apply, así que en cada disable se observa el estado
    // destino: Gaming off con IA activo → (ai=true, gaming=false).
    let mut ai = true;
    let gaming = false;
    let mut applied: Vec<String> = Vec::new();

    applied.push(super::hypr_ipc::build_ai_mode_lua());
    applied.push(super::hypr_ipc::build_gamemode_lua());
    // Gaming off: IA sigue → restaurar pristine + re-aplicar IA.
    let plan = super::mode_restore_plan(Some(&pristine), ai, gaming);
    assert_eq!(plan.len(), 2);
    applied.extend(plan);
    // IA off: nada activo → solo restaurar pristine.
    ai = false;
    let plan = super::mode_restore_plan(Some(&pristine), ai, gaming);
    assert_eq!(plan.len(), 1);
    applied.extend(plan);

    // El último plan aplicado debe ser exactamente la restauración pristine.
    let last = applied.last().cloned();
    assert_eq!(last, Some(super::build_snapshot_restore_lua(&pristine)));
}

#[test]
fn gaming_then_ai_sequence_restores_original_state() {
    let pristine = json!({"animations": {"enabled": true}});
    // Secuencia Gaming on → IA on → IA off → Gaming off (orden inverso).
    // Banderas observadas en cada disable (se guardan antes del apply):
    // IA off con Gaming activo → (ai=false, gaming=true); después todo off.
    let mut gaming = true;
    let ai = false;

    // IA off con Gaming activo → pristine + re-aplicar Gaming.
    let plan = super::mode_restore_plan(Some(&pristine), ai, gaming);
    assert_eq!(plan.len(), 2);
    assert_eq!(plan[0], super::build_snapshot_restore_lua(&pristine));
    assert_eq!(plan[1], super::hypr_ipc::build_gamemode_lua());
    // Gaming off → solo pristine.
    gaming = false;
    let plan = super::mode_restore_plan(Some(&pristine), ai, gaming);
    assert_eq!(plan.len(), 1);
    assert_eq!(plan[0], super::build_snapshot_restore_lua(&pristine));
}

#[test]
fn reactivation_does_not_need_new_snapshot_capture() {
    // El snapshot lo toma el primer modo; re-activaciones no lo pisan
    // (ensure_mode_pristine es idempotente sobre Option::is_some).
    let pristine = json!({"animations": {"enabled": true}});
    let first = super::build_snapshot_restore_lua(&pristine);
    // Ciclos on/off repetidos: el plan final siempre vuelve al pristine.
    for _ in 0..3 {
        let plan = super::mode_restore_plan(Some(&pristine), false, false);
        assert_eq!(plan.len(), 1);
        assert_eq!(plan[0], first);
    }
}
