<?php
defined('IN_DISCUZ') || exit('Access Denied');

loadcache('plugin');
$settings = $_G['cache']['plugin']['pokemon'] ?? [];
require_once __DIR__ . '/game_access.php';

$is_admin = (int) ($_G['adminid'] ?? 0) === 1;
$is_pokemon_staff = pm_game_is_staff($settings);
$game_staff = $is_pokemon_staff;
$index = isset($_GET['index']) ? preg_replace('/[^a-z_]/', '', $_GET['index']) : 'game';

// 后台写请求：前端（tairitsu 后台）把管理动作 POST 到 index=admin，
// 动作名形如 set::global_config / get::pokemon，由 admin/dispatch.php 分派。
// 这段原在 Dioxus 的 admincp.inc.php 里；那个页面删除后入口收到这里——
// 页面渲染（admin.inc.php）与写请求共用同一个 index，权限门禁同源：
// 管理员或插件配置指名的宠物管理员，且必须通过本站 formhash（防 CSRF）。
if (($_SERVER['REQUEST_METHOD'] ?? 'GET') === 'POST' && $index === 'admin') {
    header('Content-Type: application/json; charset=utf-8');
    require_once __DIR__ . '/security.php';
    if (!$is_admin && !$is_pokemon_staff) {
        echo json_encode(['success' => false, 'reason' => lang('plugin/pokemon', 'admin_only')], JSON_UNESCAPED_UNICODE);
        exit;
    }
    if (!pm_formhash_ok()) {
        echo json_encode(['success' => false, 'reason' => 'formhash 校验失败，请刷新页面后重试'], JSON_UNESCAPED_UNICODE);
        exit;
    }
    $action = isset($_POST['action']) ? $_POST['action'] : '';
    if (!$action) {
        $raw = file_get_contents('php://input');
        $json = json_decode($raw, true);
        if ($json && isset($json['action'])) {
            $action = $json['action'];
        }
    }
    $direct_actions = [
        'get_wild_pokemons_for_map',
        'add_pokemon_to_map',
        'remove_pokemon_from_map',
        'get_pokemon_types_by_ids',
    ];
    $parts = explode('::', $action);
    $target = $parts[1] ?? '';
    if ($target || in_array($action, $direct_actions, true)) {
        include __DIR__ . '/admin/dispatch.php';
    } else {
        echo json_encode(['success' => false, 'reason' => 'Invalid action']);
    }
    exit;
}

if (isset($_GET['endpoint'])) {
    $endpoint = $_GET['endpoint'];
    if (preg_match('/^[a-z_]+$/', $endpoint)) {
        // badge/avatar 是图片端点，不能套 JSON 响应头。
        if ($endpoint !== 'badge' && $endpoint !== 'avatar') {
            @header('Content-Type: application/json; charset=utf-8');
            @header('Cache-Control: no-store, no-cache, must-revalidate');
        }

        $api_files = [
            'pokemon' => 'pokemon.php',
            'battle' => 'battle.php',
            'shop' => 'shop.php',
            'evolution' => 'evolution.php',
            'user' => 'user.php',
            'topics' => 'topics.php',
            'admin' => 'admin.php',
            'config' => 'config.php',
            'boss' => 'boss.php',
            'badge' => 'badge.php',
            'badges' => 'badges.php',
            'avatar' => 'avatar.php',
        ];

        if (isset($api_files[$endpoint])) {
            $api_file = __DIR__ . '/api/' . $api_files[$endpoint];
            if (file_exists($api_file)) {
                define('API_ROUTED', true);
                // 标记当前路由的 endpoint 名，供 boss.php 等函数被其他端点
                // 复用的文件区分"作为端点被路由"与"被 battle.php 引入"
                define('API_ENDPOINT', $endpoint);
                // 公告和图片仍可读取，管理入口继续执行自己的权限检查。
                // index=admin 不能豁免 endpoint=battle 等游戏操作。
                if (!$game_staff && !in_array($endpoint, ['admin', 'config', 'badge', 'badges', 'avatar'], true)
                    && pm_game_is_closed($settings)) {
                    require_once __DIR__ . '/api/index.php';
                    api_error(lang('plugin/pokemon', 'system_closed'), 503, null, 'game_closed');
                }
                include_once $api_file;
                return;
            }
        }
    }

    echo json_encode([
        'success' => false,
        'error' => 'Invalid API endpoint',
        'code' => 400,
        'timestamp' => time()
    ], JSON_UNESCAPED_UNICODE);
    return;
}

if ($index !== 'admin' && !$game_staff && pm_game_is_closed($settings)) {
    showmessage(lang('plugin/pokemon', 'system_closed'));
}

$allowed_routes = ['game', 'admin'];
if (!in_array($index, $allowed_routes)) {
    showmessage(lang('plugin/pokemon', 'invalid_route'));
}

if ($index === 'game') {
    include_once __DIR__ . '/game.inc.php';
    return;
}

if ($index === 'admin') {
    include_once __DIR__ . '/admin.inc.php';
    return;
}
