//! Validate responses produced by real PHP routes, rather than duplicated JSON.
use _utils::types::api_battle::{BattleItemsResponse, BattleScene, SkillSelectionResponse};
use _utils::types::api_map::{MapMode, MapsResponse};
use _utils::types::api_user::InventoryResponse;
use serde_json::Value;

#[test]
#[ignore = "Run scripts/test/live_database.php first and set TSDM_API_CONTRACT_FIXTURES"]
fn real_php_responses_match_rust_models() {
    let path = std::env::var("TSDM_API_CONTRACT_FIXTURES")
        .expect("TSDM_API_CONTRACT_FIXTURES must point to freshly generated PHP responses");
    let fixtures: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    for name in [
        "start", "pp_used", "healed", "retried", "turn", "recover", "captured",
    ] {
        let scene: BattleScene = serde_json::from_value(fixtures[name].clone())
            .unwrap_or_else(|error| panic!("PHP {name} response: {error}"));
        assert!(
            scene.engine_battle_id > 0,
            "{name} must identify its engine row"
        );
        assert!(
            scene.revision > 0,
            "{name} must expose a committed revision"
        );
        assert_eq!(scene.my_pokemon.instance_id, 501);
        assert_eq!(scene.my_pokemon.id, 1);
    }
    let items: BattleItemsResponse = serde_json::from_value(fixtures["items"].clone()).unwrap();
    assert!(items
        .items
        .iter()
        .any(|item| item.id == 18 && item.nums == 10));
    let selection: SkillSelectionResponse =
        serde_json::from_value(fixtures["pp_selection"].clone()).unwrap();
    assert!(selection.requires_skill_selection);
    assert_eq!(selection.item_id, 18);
    assert_eq!(selection.available_skills[0].id, 701);
    assert_eq!(selection.available_skills[0].skill_id, 12);
    assert_eq!(selection.available_skills[0].current_pp, 2);
    assert_eq!(selection.available_skills[0].max_pp, 20);
    let inventory: InventoryResponse =
        serde_json::from_value(fixtures["inventory"].clone()).unwrap();
    assert_eq!(inventory.total, 3);
    assert!(inventory
        .items
        .iter()
        .any(|item| item.type_id == 18 && item.id != 18));

    for name in ["boss_maps", "hybrid_maps"] {
        let maps: MapsResponse = serde_json::from_value(fixtures[name].clone()).unwrap();
        let map = maps.maps.iter().find(|map| map.id == 1).unwrap();
        assert_eq!(map.mode.has_wild_pokemon(), name == "hybrid_maps");
        assert!(match &map.mode {
            MapMode::Boss { .. } => name == "boss_maps",
            MapMode::Hybrid { .. } => name == "hybrid_maps",
            MapMode::Wild => false,
        });
        let bosses = map.mode.get_bosses();
        assert_eq!(bosses[0].boss_index, Some(1));
        assert_eq!(bosses[0].level, 50);
        assert_eq!(bosses[1].boss_index, Some(0));
        assert_eq!(bosses[1].level, 80);
        assert_eq!(bosses[0].pokemon_type_id, bosses[1].pokemon_type_id);
    }
    for name in ["boss_start", "boss_turn", "boss_victory"] {
        let scene: BattleScene = serde_json::from_value(fixtures[name].clone()).unwrap();
        assert!(scene.wild_pokemon.is_boss);
        assert_eq!(scene.wild_pokemon.boss_multiplier, 3.0);
        assert!(scene.wild_pokemon.name.starts_with("[BOSS] "));
        assert_eq!(scene.battle_over, name == "boss_victory");
    }
}
