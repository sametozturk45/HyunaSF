-- =====================================================================================================================
-- _init/010_users.sql
--
-- Uygulama kullanıcılarını oluşturur ve parolalarını ayarlar.
--
--   hyn_read  : sadece okuma
--   hyn_auth  : account üzerinde okuma + kısıtlı (tablo/kolon bazlı) yazma
--   hyn_super : YALNIZCA uygulama şemalarında tam yetki (mysql şeması ve sunucu yönetimi root'ta kalır)
--   hyn_game  : oyunun ihtiyacına göre tablo bazlı yetkiler
--
-- YETKİLER (GRANT) BU DOSYADA DEĞİLDİR. Kullanıcıların erişeceği şemalar henüz yok; her şema kendi klasöründe
-- kendi yetki scriptini taşır. Böylece bir şema silindiğinde/eklendiğinde yetkileri de onunla birlikte gider/gelir.
--
-- Parolalar scriptte yazılı değildir. rebuild.sh, .env dosyasındaki değerleri bu scriptten önce oturum değişkeni
-- olarak verir: @hyn_read_password, @hyn_auth_password, @hyn_super_password, @hyn_game_password
--
-- Idempotent: kullanıcı yoksa oluşturulur, varsa yeniden oluşturulmaz (mevcut yetkileri korunur) ve parolası
-- .env'deki değere eşitlenir.
--
-- Host '%': sunucu portu yalnızca 127.0.0.1'e yayınlandığı için dışarıdan erişim zaten yok; container ağındaki
-- servisler değişken IP'lerden bağlandığı için host kısıtı burada değil ağ seviyesinde yapılır.
-- =====================================================================================================================

SET SESSION lock_wait_timeout = 10;

DELIMITER //

-- Parolalar verilmeden çalıştırılırsa boş parolalı kullanıcı oluşmasın diye en başta durdur.
BEGIN NOT ATOMIC
    IF @hyn_read_password IS NULL OR @hyn_read_password = ''
        OR @hyn_auth_password IS NULL OR @hyn_auth_password = ''
        OR @hyn_super_password IS NULL OR @hyn_super_password = ''
        OR @hyn_game_password IS NULL OR @hyn_game_password = ''
    THEN
        SIGNAL SQLSTATE '45000'
            SET MESSAGE_TEXT = '010_users.sql: parola degiskenleri tanimli degil. Scripti rebuild.sh ile calistirin.';
    END IF;
END //

DELIMITER ;

-- ---------------------------------------------------------------------------------------------------------------------
-- hyn_read: sadece okuma
-- ---------------------------------------------------------------------------------------------------------------------
EXECUTE IMMEDIATE CONCAT('CREATE USER IF NOT EXISTS ''hyn_read''@''%'' IDENTIFIED BY ', QUOTE(@hyn_read_password));
EXECUTE IMMEDIATE CONCAT('ALTER USER ''hyn_read''@''%'' IDENTIFIED BY ', QUOTE(@hyn_read_password));

-- ---------------------------------------------------------------------------------------------------------------------
-- hyn_auth: account üzerinde okuma + kısıtlı yazma
-- ---------------------------------------------------------------------------------------------------------------------
EXECUTE IMMEDIATE CONCAT('CREATE USER IF NOT EXISTS ''hyn_auth''@''%'' IDENTIFIED BY ', QUOTE(@hyn_auth_password));
EXECUTE IMMEDIATE CONCAT('ALTER USER ''hyn_auth''@''%'' IDENTIFIED BY ', QUOTE(@hyn_auth_password));

-- ---------------------------------------------------------------------------------------------------------------------
-- hyn_super: tam okuma ve yazma
-- ---------------------------------------------------------------------------------------------------------------------
EXECUTE IMMEDIATE CONCAT('CREATE USER IF NOT EXISTS ''hyn_super''@''%'' IDENTIFIED BY ', QUOTE(@hyn_super_password));
EXECUTE IMMEDIATE CONCAT('ALTER USER ''hyn_super''@''%'' IDENTIFIED BY ', QUOTE(@hyn_super_password));

-- ---------------------------------------------------------------------------------------------------------------------
-- hyn_game: oyunun ihtiyacına göre tablo bazlı yetkiler
-- ---------------------------------------------------------------------------------------------------------------------
EXECUTE IMMEDIATE CONCAT('CREATE USER IF NOT EXISTS ''hyn_game''@''%'' IDENTIFIED BY ', QUOTE(@hyn_game_password));
EXECUTE IMMEDIATE CONCAT('ALTER USER ''hyn_game''@''%'' IDENTIFIED BY ', QUOTE(@hyn_game_password));

-- Parolalar oturumda gereğinden uzun kalmasın.
SET @hyn_read_password = NULL, @hyn_auth_password = NULL, @hyn_super_password = NULL, @hyn_game_password = NULL;
