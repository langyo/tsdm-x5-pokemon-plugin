-- 世界地图标记布局纠正：3 行 × 5 列等距网格（行距 32、列距 18），
-- 逐个地区落到固定格位，标记不再沿旧推断坐标歪斜散布。
--
-- 旧布局由 2026-12-fill-map-positions.sql 写入（按名称/site 链条归入地区后
-- 铺一套手工基点），坐标与地区并不构成可读的排布。这里把每个地区移到
-- 网格格位上：
--   y=18 行：山脉 北部 天空 海洋 特殊
--   y=50 行：西部 野外 中央 东部 城市
--   y=82 行：火山 洞窟 南部 初代 关都
-- 下沿一行（y>=70）的标签由前端翻到点的上方（.marker-label-above），不压画布。
--
-- 幂等且不动管理员自定义：坐标只在「仍是旧布局值」或「未动过的 50/50 默认」
-- 时才改写；管理员在后台改过的坐标一律保留。region 为空的行先按前版同序
-- 链条归入地区（同样是幂等填空）。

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

-- —— 第二段：坐标落到网格格位 ——
-- 条件里的「旧值」是该地区在 2026-12-fill-map-positions.sql 里铺下的坐标；
-- 50/50 是种子/历史数据的未改动默认。两者都表明坐标没被管理员定制过。
UPDATE `pm_map` SET `pos_x` = 14, `pos_y` = 18 WHERE `region` = '山脉' AND ((`pos_x` = 25 AND `pos_y` = 12) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 32, `pos_y` = 18 WHERE `region` = '北部' AND ((`pos_x` = 59 AND `pos_y` = 12) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 50, `pos_y` = 18 WHERE `region` = '天空' AND ((`pos_x` = 42 AND `pos_y` = 12) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 68, `pos_y` = 18 WHERE `region` = '海洋' AND ((`pos_x` = 76 AND `pos_y` = 12) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 86, `pos_y` = 18 WHERE `region` = '特殊' AND ((`pos_x` = 8 AND `pos_y` = 30) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 14, `pos_y` = 50 WHERE `region` = '西部' AND ((`pos_x` = 25 AND `pos_y` = 48) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 32, `pos_y` = 50 WHERE `region` = '野外' AND ((`pos_x` = 42 AND `pos_y` = 30) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 50, `pos_y` = 50 WHERE `region` = '中央' AND ((`pos_x` = 59 AND `pos_y` = 48) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 68, `pos_y` = 50 WHERE `region` = '东部' AND ((`pos_x` = 76 AND `pos_y` = 30) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 86, `pos_y` = 50 WHERE `region` = '城市' AND ((`pos_x` = 76 AND `pos_y` = 48) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 14, `pos_y` = 82 WHERE `region` = '火山' AND ((`pos_x` = 25 AND `pos_y` = 66) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 32, `pos_y` = 82 WHERE `region` = '洞窟' AND ((`pos_x` = 59 AND `pos_y` = 66) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 50, `pos_y` = 82 WHERE `region` = '南部' AND ((`pos_x` = 42 AND `pos_y` = 84) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 68, `pos_y` = 82 WHERE `region` = '初代' AND ((`pos_x` = 8 AND `pos_y` = 12) OR (`pos_x` = 50 AND `pos_y` = 50));
UPDATE `pm_map` SET `pos_x` = 86, `pos_y` = 82 WHERE `region` = '关都' AND ((`pos_x` = 76 AND `pos_y` = 84) OR (`pos_x` = 50 AND `pos_y` = 50));
