-- =====================================================================================================================
-- log/900_grants.sql
--
-- hyn_log şemasının yetkileri. Şemadaki tüm tablolar oluşturulduktan sonra çalışır (900).
--
--   hyn_read  : şemada sadece okuma (günlük sayfaları, analiz)
--   hyn_game  : üç tabloya yalnız EKLEME. Okuyamaz, değiştiremez, silemez: sunucu ele geçirilse bile geçmiş kayıtlar
--               okunamaz ve silinemez. management_action'a ekleme, sunucunun yönetim kanalından gelen işlemler içindir.
--   hyn_super : şemada tam yetki (GRANT OPTION hariç). Yönetim aracı kendi işlemini bu kullanıcıyla ekler.
--   hyn_auth  : yetki yok; auth çekirdeği buraya yazmaz.
--
-- Eski kayıtları silme yetkisi hiçbir servis kullanıcısında yoktur: süresi dolanları zamanlanmış işler, onları kuran
-- root'un yetkisiyle siler (050_retention.sql).
--
-- Idempotent: GRANT zaten verilmiş bir yetkiyi tekrar verdiğinde hata vermez.
-- =====================================================================================================================

SET SESSION lock_wait_timeout = 10;

GRANT SELECT ON hyn_log.* TO 'hyn_read'@'%';

GRANT ALL PRIVILEGES ON hyn_log.* TO 'hyn_super'@'%';

GRANT INSERT ON hyn_log.game_event        TO 'hyn_game'@'%';
GRANT INSERT ON hyn_log.chat_message      TO 'hyn_game'@'%';
GRANT INSERT ON hyn_log.management_action TO 'hyn_game'@'%';
