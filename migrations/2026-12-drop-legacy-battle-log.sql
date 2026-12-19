-- 旧版 PvP 日志表 pm_battle_log 已无任何读写，这里为已安装站点清理。
-- DROP TABLE IF EXISTS 本身幂等，本脚本可安全重跑。
DROP TABLE IF EXISTS `pm_battle_log`;
