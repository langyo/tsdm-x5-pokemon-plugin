-- 世界地图地区数据固化（pm_map.region / pos_x / pos_y，百分比画布）。
-- 旧版 battle.php 对 region 为空的地图按「名称关键词 → site → 兜底野外」的
-- 链条在读取时现算地区；这里把同一条推断链一次性固化成数据，并给每个地区
-- 一个互不重叠的基点（17×18 网格，任意两格 |dx|>=17 或 |dy|>=18）。
-- 幂等可重跑：region 只填空串（region=''），pos 只填 untouched 默认
-- （pos_x=50 且 pos_y=50），绝不覆盖管理员已改的值。
-- 分两段写：第一段按链条优先序（名称 1-8 → site → 兜底）只填 region，不带
-- pos 守卫——否则已自定义坐标但 region 仍为空的行会永远留在空 region；
-- 第二段为每个地区铺基点坐标。海洋、洞窟各有名称/site 两条归入路径，坐标
-- 统一放到第二段，避免只接住先归入的那一批。沙漠 (8,84) 当前无地图，保留
-- 形状以便未来数据直接落位；初代/关都随种子自带 region，只铺坐标。

-- —— 第一段：region 固化（与 battle.php 原推断链同序）——

-- 名称含 天元/山木/金水 → 中央
UPDATE `pm_map` SET `region` = '中央' WHERE `region` = '' AND (`name` LIKE '%天元%' OR `name` LIKE '%山木%' OR `name` LIKE '%金水%');
-- 名称含 104/森林/石之洞窟 → 北部
UPDATE `pm_map` SET `region` = '北部' WHERE `region` = '' AND (`name` LIKE '%104%' OR `name` LIKE '%森林%' OR `name` LIKE '%石之洞窟%');
-- 名称含 110/流星/115 → 东部
UPDATE `pm_map` SET `region` = '东部' WHERE `region` = '' AND (`name` LIKE '%110%' OR `name` LIKE '%流星%' OR `name` LIKE '%115%');
-- 名称含 烟特/凸凹/日落 → 南部
UPDATE `pm_map` SET `region` = '南部' WHERE `region` = '' AND (`name` LIKE '%烟特%' OR `name` LIKE '%凸凹%' OR `name` LIKE '%日落%');
-- 名称含 118/121/墓 → 西部
UPDATE `pm_map` SET `region` = '西部' WHERE `region` = '' AND (`name` LIKE '%118%' OR `name` LIKE '%121%' OR `name` LIKE '%墓%');
-- 名称含 水道/海 → 海洋（「海」先于「海底」，与原链一致）
UPDATE `pm_map` SET `region` = '海洋' WHERE `region` = '' AND (`name` LIKE '%水道%' OR `name` LIKE '%海%');
-- 名称含 海底/双鹿/觉醒 → 洞窟（海底已被上一条收入海洋，这里兜双鹿/觉醒）
UPDATE `pm_map` SET `region` = '洞窟' WHERE `region` = '' AND (`name` LIKE '%海底%' OR `name` LIKE '%双鹿%' OR `name` LIKE '%觉醒%');
-- 名称含 火山/殿元/梦之 → 特殊
UPDATE `pm_map` SET `region` = '特殊' WHERE `region` = '' AND (`name` LIKE '%火山%' OR `name` LIKE '%殿元%' OR `name` LIKE '%梦之%');
-- site: s/b/o/p → 海洋
UPDATE `pm_map` SET `region` = '海洋' WHERE `region` = '' AND `site` IN ('s','b','o','p');
-- site: c → 洞窟
UPDATE `pm_map` SET `region` = '洞窟' WHERE `region` = '' AND `site` = 'c';
-- site: m → 山脉
UPDATE `pm_map` SET `region` = '山脉' WHERE `region` = '' AND `site` = 'm';
-- site: h → 天空
UPDATE `pm_map` SET `region` = '天空' WHERE `region` = '' AND `site` = 'h';
-- site: d → 沙漠
UPDATE `pm_map` SET `region` = '沙漠' WHERE `region` = '' AND `site` = 'd';
-- site: f/t/v/n → 城市
UPDATE `pm_map` SET `region` = '城市' WHERE `region` = '' AND `site` IN ('f','t','v','n');
-- site: k → 火山
UPDATE `pm_map` SET `region` = '火山' WHERE `region` = '' AND `site` = 'k';
-- 兜底：仍空 region 的一律野外（此条只填 region，坐标在第二段）
UPDATE `pm_map` SET `region` = '野外' WHERE `region` = '';

-- —— 第二段：铺基点坐标（只动仍是 50/50 默认值的行）——

UPDATE `pm_map` SET `pos_x` = 59, `pos_y` = 48 WHERE `region` = '中央' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 59, `pos_y` = 12 WHERE `region` = '北部' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 76, `pos_y` = 30 WHERE `region` = '东部' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 42, `pos_y` = 84 WHERE `region` = '南部' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 25, `pos_y` = 48 WHERE `region` = '西部' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 76, `pos_y` = 12 WHERE `region` = '海洋' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 59, `pos_y` = 66 WHERE `region` = '洞窟' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 8, `pos_y` = 30 WHERE `region` = '特殊' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 25, `pos_y` = 12 WHERE `region` = '山脉' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 42, `pos_y` = 12 WHERE `region` = '天空' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 8, `pos_y` = 84 WHERE `region` = '沙漠' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 76, `pos_y` = 48 WHERE `region` = '城市' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 25, `pos_y` = 66 WHERE `region` = '火山' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 8, `pos_y` = 12 WHERE `region` = '初代' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 76, `pos_y` = 84 WHERE `region` = '关都' AND `pos_x` = 50 AND `pos_y` = 50;
UPDATE `pm_map` SET `pos_x` = 42, `pos_y` = 30 WHERE `region` = '野外' AND `pos_x` = 50 AND `pos_y` = 50;
