-- Added by HyunaSF: the original `account` dump has no `mileage` column, but GD_REQUEST_CHARGE_CASH
-- (mileage charges) updates it. This file runs after the dumps so their positional INSERTs stay valid.
-- Existing volumes need the same statement once:
--   ALTER TABLE srv1_account.account ADD COLUMN mileage bigint(20) NOT NULL DEFAULT 0 AFTER cash;
USE `srv1_account`;
ALTER TABLE `account` ADD COLUMN `mileage` bigint(20) NOT NULL DEFAULT 0 AFTER `cash`;
