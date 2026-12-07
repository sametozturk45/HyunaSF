-- =====================================================================================================================
-- account/900_grants.sql
--
-- hyn_account şemasının yetkileri. Şemadaki tüm tablolar oluşturulduktan sonra çalışır (900).
--
--   hyn_read  : şemada sadece okuma
--   hyn_super : şemada tam yetki (GRANT OPTION hariç)
--   hyn_auth  : account üzerinde okuma. "Kısıtlı yazma" kolonları netleşince buraya kolon bazlı UPDATE eklenecek.
--   hyn_game  : henüz yetki yok; oyunun ihtiyacına göre tablo bazlı eklenecek.
--
-- Idempotent: GRANT zaten verilmiş bir yetkiyi tekrar verdiğinde hata vermez.
-- =====================================================================================================================

SET SESSION lock_wait_timeout = 10;

GRANT SELECT ON hyn_account.* TO 'hyn_read'@'%';

GRANT ALL PRIVILEGES ON hyn_account.* TO 'hyn_super'@'%';

GRANT SELECT ON hyn_account.account TO 'hyn_auth'@'%';
