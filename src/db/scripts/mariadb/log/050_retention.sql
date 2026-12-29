-- =====================================================================================================================
-- log/050_retention.sql
--
-- Süresi dolan kayıtları silen zamanlanmış işler (EVENT). Karar: kullanıcı, 2026-12-28; amaç şemanın sınırsız
-- büyümemesi ve silmenin sunucuya yük bindirmemesi.
--
--   game_event        : 90 gün    ev_game_event_delete_expired    her saatin 10. dakikası
--   chat_message      : 30 gün    ev_chat_message_delete_expired  her saatin 40. dakikası
--   management_action : süresiz; denetim kaydıdır, onu silen bir iş bilerek YOKTUR
--
-- Neden saatte bir, küçük parçalarla
--   Her DELETE en çok 5000 satır siler ve kendi işlemidir: kilitler parça bitince bırakılır, ardından yarım saniye
--   beklenir; oyunun INSERT'leri bütün silmeyi beklemez. Bir çalışma en çok 20 parça (100.000 satır) siler; birikmiş kayıt sonraki saatlere
--   yayılır. Kapasite tablo başına günde 2,4 milyon satırdır: günlük kayıt bunu aşarsa max_batches büyütülmelidir.
--   Gecelik tek iş seçilmedi: sunucu o saatte kapalıysa o günün silmesi atlanırdı.
--
-- Neden tablo başına ayrı iş
--   Birindeki hata (ör. kilit zaman aşımı) işi o anda bitirir; öbür tablonun silmesi bundan etkilenmez. Hata sunucunun
--   loguna düşer, sonraki saat yeniden denenir. Beklenen satır kilidi için sınır 5 saniyedir.
--
-- Silme ix_<tablo>_event_date index'iyle yapılır (020 ve 030): ORDER BY event_date, id + LIMIT en eskiden başlar ve
-- parça dolunca durur, tabloyu taramaz. Sınır çalışmanın başında bir kez hesaplanır; tam 90 (30) günlük satır kalır.
--
-- event_date UTC olduğu için sınır UTC_TIMESTAMP ile hesaplanır; sunucunun saat dilimi sonucu değiştirmez.
--
-- Zamanlayıcı açık olmalıdır (event_scheduler = ON; bu sunucuda conf/hyunasf.cnf). Kapalıysa işler kurulur ama hiç
-- çalışmaz. İşler kuran kullanıcının (root) yetkisiyle çalışır; hiçbir servis kullanıcısına DELETE verilmez.
--
-- InnoDB silinen satırların yerini dosyadan geri vermez, yeni satırlar için kullanır: dosya küçülmez, büyümesi durur.
--
-- Motora özgü: CREATE EVENT, DELETE ... ORDER BY ... LIMIT, DELIMITER (mariadb istemcisi). Başka motorda aynı işi
-- dışarıdan bir zamanlayıcı yapar. MariaDB 10.6 ve 12.3'te çalışır.
--
-- Idempotent: CREATE OR REPLACE; süre bu dosyada değiştirilip betik yeniden çalıştırılınca yeni değer geçerli olur.
-- =====================================================================================================================

SET SESSION lock_wait_timeout = 10;
SET SESSION time_zone = '+00:00';    -- STARTS bu saat dilimiyle okunur

DELIMITER $$

-- ---------------------------------------------------------------------------------------------------------------------
-- game_event: 90 gün
-- ---------------------------------------------------------------------------------------------------------------------
CREATE OR REPLACE EVENT hyn_log.ev_game_event_delete_expired
    ON SCHEDULE EVERY 1 HOUR STARTS '2026-01-01 00:10:00'
    ON COMPLETION PRESERVE
    ENABLE
    COMMENT '90 günden eski oyun olaylarını siler'
DO
BEGIN
    DECLARE oldest_kept   DATETIME(3)  DEFAULT UTC_TIMESTAMP(3) - INTERVAL 90 DAY;
    DECLARE max_batches   INT UNSIGNED DEFAULT 20;
    DECLARE batch_number  INT UNSIGNED DEFAULT 0;
    DECLARE deleted_count INT UNSIGNED DEFAULT 0;

    SET SESSION innodb_lock_wait_timeout = 5;

    delete_batches: LOOP
        DELETE FROM hyn_log.game_event
        WHERE event_date < oldest_kept
        ORDER BY event_date, id
        LIMIT 5000;

        SET deleted_count = ROW_COUNT();
        SET batch_number = batch_number + 1;

        IF deleted_count < 5000 OR batch_number >= max_batches THEN
            LEAVE delete_batches;
        END IF;

        DO SLEEP(0.5);    -- parçalar arasında kilit tutulmaz
    END LOOP;
END$$

-- ---------------------------------------------------------------------------------------------------------------------
-- chat_message: 30 gün
-- ---------------------------------------------------------------------------------------------------------------------
CREATE OR REPLACE EVENT hyn_log.ev_chat_message_delete_expired
    ON SCHEDULE EVERY 1 HOUR STARTS '2026-01-01 00:40:00'
    ON COMPLETION PRESERVE
    ENABLE
    COMMENT '30 günden eski sohbet mesajlarını siler'
DO
BEGIN
    DECLARE oldest_kept   DATETIME(3)  DEFAULT UTC_TIMESTAMP(3) - INTERVAL 30 DAY;
    DECLARE max_batches   INT UNSIGNED DEFAULT 20;
    DECLARE batch_number  INT UNSIGNED DEFAULT 0;
    DECLARE deleted_count INT UNSIGNED DEFAULT 0;

    SET SESSION innodb_lock_wait_timeout = 5;

    delete_batches: LOOP
        DELETE FROM hyn_log.chat_message
        WHERE event_date < oldest_kept
        ORDER BY event_date, id
        LIMIT 5000;

        SET deleted_count = ROW_COUNT();
        SET batch_number = batch_number + 1;

        IF deleted_count < 5000 OR batch_number >= max_batches THEN
            LEAVE delete_batches;
        END IF;

        DO SLEEP(0.5);    -- parçalar arasında kilit tutulmaz
    END LOOP;
END$$

DELIMITER ;
