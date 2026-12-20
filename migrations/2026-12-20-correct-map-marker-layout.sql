-- 世界地图标记布局：回归旧版（#172 之前推断链）的自然散布观感。
--
-- #172 把旧推断链的坐标一次性写进数据库，但那些坐标手工摆放得很歪；
-- #175 直接把 15 个地区摆成 3×5 网格，均匀得不像地图了。
-- 本脚本改回旧版推断链的地理分布（中央居中、四向散开、海洋在东北、
-- 洞窟/火山/南部贴下沿），只对会互相压盖的几处做小幅避让：
-- 天空下拉出空间给北部、火山下移到下沿一行、关都/初代补上位置。
--
-- 幂等，且只在坐标仍是已知的「自动铺的旧值」时改写（#172 的手工基点、
-- #175 的 3×5 网格、或未动过的 50/50 默认）；管理员在后台改过的坐标保留。
-- region 为空的行先按前版同序链条归入地区（幂等填空）。

-- —— 第一段：region 回填（与 2026-12-fill-map-positions.sql 同序，幂等）——
UPDATE `pm_map` SET `region` = '中央' WHERE `region` = '' AND (`name` LIKE '%天元%' OR `name` LIKE '%山木%' OR `name` LIKE '%金水%');
UPDATE `pm_map` SET `region` = '北部' WHERE `region` = '' AND (`name` LIKE '%104%' OR `name` LIKE '%森林%' OR `name` LIKE '%石之洞窟%');
UPDATE `pm_map` SET `region` = '东部' WHERE `region` = '' AND (`name` LIKE '%110%' OR `name` LIKE '%流星%' OR `name` LIKE '%115%');
UPDATE `pm_map` SET `region` = '南部' WHERE `region` = '' AND (`name` LIKE '%烟特%' OR `name` LIKE '%凸凹%' OR `name` LIKE '%日落%');
UPDATE `pm_map` SET `region` = '西部' WHERE `region` = '' AND (`name` LIKE '%118%' OR `name` LIKE '%121%' OR `name` LIKE '%墓%');
UPDATE `pm_map` SET `region` = '海洋' WHERE `region` = '' AND (`name` LIKE '%水道%' OR `name` LIKE '%海%');
UPDATE `pm_map` SET `region` = '洞窟' WHERE `region` = '' AND (`name` LIKE '%海底%' OR `name` LIKE '%双鹿%' OR `name` LIKE '%觉醒%');
UPDATE `pm_map` SET `region` = '特殊' WHERE `region` = '' AND (`name` LIKE '%火山%' OR `name` LIKE '%殿元%' OR `name` LIKE '%梦之%');
UPDATE `pm_map` SET `region` = '海洋' WHERE `region` = '' AND `site` IN ('s','b','o','p');
UPDATE `pm_map` SET `region` = '洞窟' WHERE `region` = '' AND `site` = 'c';
UPDATE `pm_map` SET `region` = '山脉' WHERE `region` = '' AND `site` = 'm';
UPDATE `pm_map` SET `region` = '天空' WHERE `region` = '' AND `site` = 'h';
UPDATE `pm_map` SET `region` = '沙漠' WHERE `region` = '' AND `site` = 'd';
UPDATE `pm_map` SET `region` = '城市' WHERE `region` = '' AND `site` IN ('f','t','v','n');
UPDATE `pm_map` SET `region` = '火山' WHERE `region` = '' AND `site` = 'k';
UPDATE `pm_map` SET `region` = '野外' WHERE `region` = '';

-- —— 第二段：坐标回到旧版的自然分布 ——
-- WHERE 里「旧值」是 2026-12-fill-map-positions.sql 铺下的手工基点；
-- 「网格值」是 v0.1.34 首包里的 3×5 网格；50/50 是未改动的默认。
UPDATE `pm_map` SET `pos_x` = 50, `pos_y` = 10 WHERE `region` = '天空' AND ((`pos_x` = 42 AND `pos_y` = 12) OR (`pos_x` = 50 AND `pos_y` = 18) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 50, `pos_y` = 30 WHERE `region` = '北部' AND ((`pos_x` = 59 AND `pos_y` = 12) OR (`pos_x` = 32 AND `pos_y` = 18) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 15, `pos_y` = 25 WHERE `region` = '特殊' AND ((`pos_x` = 8 AND `pos_y` = 30) OR (`pos_x` = 86 AND `pos_y` = 18) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 30, `pos_y` = 25 WHERE `region` = '山脉' AND ((`pos_x` = 25 AND `pos_y` = 12) OR (`pos_x` = 14 AND `pos_y` = 18) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 85, `pos_y` = 25 WHERE `region` = '海洋' AND ((`pos_x` = 76 AND `pos_y` = 12) OR (`pos_x` = 68 AND `pos_y` = 18) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 38, `pos_y` = 38 WHERE `region` = '野外' AND ((`pos_x` = 42 AND `pos_y` = 30) OR (`pos_x` = 32 AND `pos_y` = 50) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 50, `pos_y` = 50 WHERE `region` = '中央' AND ((`pos_x` = 59 AND `pos_y` = 48) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 20, `pos_y` = 50 WHERE `region` = '西部' AND ((`pos_x` = 25 AND `pos_y` = 48) OR (`pos_x` = 14 AND `pos_y` = 50) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 80, `pos_y` = 50 WHERE `region` = '东部' AND ((`pos_x` = 76 AND `pos_y` = 30) OR (`pos_x` = 68 AND `pos_y` = 50) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 60, `pos_y` = 55 WHERE `region` = '城市' AND ((`pos_x` = 76 AND `pos_y` = 48) OR (`pos_x` = 86 AND `pos_y` = 50) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 70, `pos_y` = 70 WHERE `region` = '洞窟' AND ((`pos_x` = 59 AND `pos_y` = 66) OR (`pos_x` = 32 AND `pos_y` = 82) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 28, `pos_y` = 80 WHERE `region` = '火山' AND ((`pos_x` = 25 AND `pos_y` = 66) OR (`pos_x` = 14 AND `pos_y` = 82) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 50, `pos_y` = 80 WHERE `region` = '南部' AND ((`pos_x` = 42 AND `pos_y` = 84) OR (`pos_x` = 50 AND `pos_y` = 82) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 12, `pos_y` = 80 WHERE `region` = '初代' AND ((`pos_x` = 8 AND `pos_y` = 12) OR (`pos_x` = 68 AND `pos_y` = 82) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 87, `pos_y` = 80 WHERE `region` = '关都' AND ((`pos_x` = 76 AND `pos_y` = 84) OR (`pos_x` = 86 AND `pos_y` = 82) OR (`pos_x` = 50 AND `pos_y` = 50));
