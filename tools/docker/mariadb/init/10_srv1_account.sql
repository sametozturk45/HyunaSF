/*M!999999\- enable the sandbox mode */ 
-- MariaDB dump 10.19  Distrib 10.6.28-MariaDB, for debian-linux-gnu (x86_64)
--
-- Host: localhost    Database: srv1_account
-- ------------------------------------------------------
-- Server version	10.6.28-MariaDB-ubu2204

/*!40101 SET @OLD_CHARACTER_SET_CLIENT=@@CHARACTER_SET_CLIENT */;
/*!40101 SET @OLD_CHARACTER_SET_RESULTS=@@CHARACTER_SET_RESULTS */;
/*!40101 SET @OLD_COLLATION_CONNECTION=@@COLLATION_CONNECTION */;
/*!40101 SET NAMES utf8mb4 */;
/*!40103 SET @OLD_TIME_ZONE=@@TIME_ZONE */;
/*!40103 SET TIME_ZONE='+00:00' */;
/*!40014 SET @OLD_UNIQUE_CHECKS=@@UNIQUE_CHECKS, UNIQUE_CHECKS=0 */;
/*!40014 SET @OLD_FOREIGN_KEY_CHECKS=@@FOREIGN_KEY_CHECKS, FOREIGN_KEY_CHECKS=0 */;
/*!40101 SET @OLD_SQL_MODE=@@SQL_MODE, SQL_MODE='NO_AUTO_VALUE_ON_ZERO' */;
/*!40111 SET @OLD_SQL_NOTES=@@SQL_NOTES, SQL_NOTES=0 */;

--
-- Current Database: `srv1_account`
--

CREATE DATABASE /*!32312 IF NOT EXISTS*/ `srv1_account` /*!40100 DEFAULT CHARACTER SET utf8mb4 COLLATE utf8mb4_general_ci */;

USE `srv1_account`;

--
-- Table structure for table `GameTime`
--

DROP TABLE IF EXISTS `GameTime`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `GameTime` (
  `UserID` varchar(30) NOT NULL DEFAULT '',
  `LimitDt` datetime NOT NULL DEFAULT '2030-01-01 00:00:00',
  `LimitTime` int(10) unsigned NOT NULL DEFAULT 0,
  PRIMARY KEY (`UserID`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Dumping data for table `GameTime`
--

LOCK TABLES `GameTime` WRITE;
/*!40000 ALTER TABLE `GameTime` DISABLE KEYS */;
/*!40000 ALTER TABLE `GameTime` ENABLE KEYS */;
UNLOCK TABLES;

--
-- Table structure for table `GameTimeIP`
--

DROP TABLE IF EXISTS `GameTimeIP`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `GameTimeIP` (
  `ipid` varchar(15) NOT NULL DEFAULT '',
  `LimitDt` datetime NOT NULL DEFAULT '2030-01-01 00:00:00',
  `LimitTime` int(10) unsigned NOT NULL DEFAULT 0,
  PRIMARY KEY (`ipid`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Dumping data for table `GameTimeIP`
--

LOCK TABLES `GameTimeIP` WRITE;
/*!40000 ALTER TABLE `GameTimeIP` DISABLE KEYS */;
/*!40000 ALTER TABLE `GameTimeIP` ENABLE KEYS */;
UNLOCK TABLES;

--
-- Table structure for table `account`
--

DROP TABLE IF EXISTS `account`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `account` (
  `id` int(10) unsigned NOT NULL AUTO_INCREMENT,
  `login` varchar(30) NOT NULL DEFAULT '',
  `password` varchar(45) NOT NULL DEFAULT '',
  `securitycode` varchar(7) NOT NULL DEFAULT '',
  `social_id` varchar(18) NOT NULL DEFAULT '',
  `email` varchar(64) NOT NULL DEFAULT '',
  `status` varchar(8) NOT NULL DEFAULT 'OK',
  `availDt` datetime NOT NULL DEFAULT '2000-01-01 00:00:00',
  `cash` bigint(20) NOT NULL DEFAULT 0,
  `cshield_hwid` varchar(128) NOT NULL DEFAULT '',
  `create_time` datetime NOT NULL DEFAULT current_timestamp(),
  `last_play` datetime NOT NULL DEFAULT current_timestamp(),
  `silver_expire` datetime NOT NULL DEFAULT '2000-01-01 00:00:00',
  `gold_expire` datetime NOT NULL DEFAULT '2000-01-01 00:00:00',
  `safebox_expire` datetime NOT NULL DEFAULT '2000-01-01 00:00:00',
  `autoloot_expire` datetime NOT NULL DEFAULT '2000-01-01 00:00:00',
  `fish_mind_expire` datetime NOT NULL DEFAULT '2000-01-01 00:00:00',
  `marriage_fast_expire` datetime NOT NULL DEFAULT '2000-01-01 00:00:00',
  `money_drop_rate_expire` datetime NOT NULL DEFAULT '2000-01-01 00:00:00',
  PRIMARY KEY (`id`),
  UNIQUE KEY `login` (`login`)
) ENGINE=InnoDB AUTO_INCREMENT=4 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Dumping data for table `account`
--

LOCK TABLES `account` WRITE;
/*!40000 ALTER TABLE `account` DISABLE KEYS */;
INSERT INTO `account` VALUES (1,'admin','*27AEDA0D3A56422C3F1D20DAFF0C8109058134F3','1234567','1234567','','OK','2000-01-01 00:00:00',0,'','2026-04-20 17:07:02','2026-05-06 10:27:54','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00'),(2,'kaze','*27AEDA0D3A56422C3F1D20DAFF0C8109058134F3','1234567','1234567','','OK','2000-01-01 00:00:00',0,'','2026-05-01 11:42:47','2026-05-05 07:20:07','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00'),(3,'kaze1','*27AEDA0D3A56422C3F1D20DAFF0C8109058134F3','1234567','1234567','','OK','2000-01-01 00:00:00',0,'','2026-05-01 21:49:40','2026-05-01 21:55:30','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00','2000-01-01 00:00:00');
/*!40000 ALTER TABLE `account` ENABLE KEYS */;
UNLOCK TABLES;

--
-- Table structure for table `crafting`
--

DROP TABLE IF EXISTS `crafting`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `crafting` (
  `id` tinyint(3) unsigned NOT NULL AUTO_INCREMENT,
  `category` tinyint(3) unsigned NOT NULL DEFAULT 0,
  `vnum` bigint(20) unsigned NOT NULL DEFAULT 0,
  `gold` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_vnum_1` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_amount_1` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_vnum_2` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_amount_2` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_vnum_3` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_amount_3` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_vnum_4` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_amount_4` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_vnum_5` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_amount_5` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_vnum_6` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_amount_6` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_vnum_7` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_amount_7` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_vnum_8` bigint(20) unsigned NOT NULL DEFAULT 0,
  `cost_amount_8` bigint(20) unsigned NOT NULL DEFAULT 0,
  `chance` tinyint(3) unsigned NOT NULL DEFAULT 100,
  PRIMARY KEY (`id`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Dumping data for table `crafting`
--

LOCK TABLES `crafting` WRITE;
/*!40000 ALTER TABLE `crafting` DISABLE KEYS */;
/*!40000 ALTER TABLE `crafting` ENABLE KEYS */;
UNLOCK TABLES;

--
-- Table structure for table `cshield_hwid_ban`
--

DROP TABLE IF EXISTS `cshield_hwid_ban`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `cshield_hwid_ban` (
  `hwid` varchar(128) NOT NULL DEFAULT '',
  `player` varchar(24) NOT NULL DEFAULT '',
  `who` varchar(24) NOT NULL DEFAULT '',
  `time` datetime NOT NULL DEFAULT current_timestamp(),
  PRIMARY KEY (`hwid`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Dumping data for table `cshield_hwid_ban`
--

LOCK TABLES `cshield_hwid_ban` WRITE;
/*!40000 ALTER TABLE `cshield_hwid_ban` DISABLE KEYS */;
/*!40000 ALTER TABLE `cshield_hwid_ban` ENABLE KEYS */;
UNLOCK TABLES;

--
-- Table structure for table `exp_table`
--

DROP TABLE IF EXISTS `exp_table`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `exp_table` (
  `level` int(10) unsigned NOT NULL AUTO_INCREMENT,
  `exp` bigint(20) unsigned NOT NULL DEFAULT 0,
  PRIMARY KEY (`level`)
) ENGINE=InnoDB AUTO_INCREMENT=121 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Dumping data for table `exp_table`
--

LOCK TABLES `exp_table` WRITE;
/*!40000 ALTER TABLE `exp_table` DISABLE KEYS */;
INSERT INTO `exp_table` VALUES (1,300),(2,800),(3,1500),(4,2500),(5,4300),(6,7200),(7,11000),(8,17000),(9,24000),(10,33000),(11,43000),(12,58000),(13,76000),(14,100000),(15,130000),(16,169000),(17,219000),(18,283000),(19,365000),(20,472000),(21,610000),(22,705000),(23,813000),(24,937000),(25,1077000),(26,1237000),(27,1418000),(28,1624000),(29,1857000),(30,2122000),(31,2421000),(32,2761000),(33,3145000),(34,3580000),(35,4073000),(36,4632000),(37,5194000),(38,5717000),(39,6264000),(40,6837000),(41,7600000),(42,8274000),(43,8990000),(44,9753000),(45,10560000),(46,11410000),(47,12320000),(48,13270000),(49,14280000),(50,15340000),(51,16870000),(52,18960000),(53,19980000),(54,21420000),(55,22930000),(56,24530000),(57,26200000),(58,27960000),(59,29800000),(60,32780000),(61,36060000),(62,39670000),(63,43640000),(64,48000000),(65,52800000),(66,58080000),(67,63890000),(68,70280000),(69,77310000),(70,85040000),(71,93540000),(72,102900000),(73,113200000),(74,124500000),(75,137000000),(76,150700000),(77,165700000),(78,236990000),(79,260650000),(80,286780000),(81,315380000),(82,346970000),(83,381680000),(84,419770000),(85,461760000),(86,508040000),(87,558740000),(88,614640000),(89,676130000),(90,743730000),(91,1041222000),(92,1145344200),(93,1259878620),(94,1385866482),(95,1524453130),(96,1676898443),(97,1844588288),(98,2029047116),(99,2050000000),(100,2150000000),(101,2210000000),(102,2250000000),(103,2280000000),(104,2310000000),(105,2330000000),(106,2350000000),(107,2370000000),(108,2390000000),(109,2400000000),(110,2410000000),(111,2420000000),(112,2430000000),(113,2440000000),(114,2450000000),(115,2460000000),(116,2470000000),(117,2480000000),(118,2490000000),(119,2490000000),(120,2500000000);
/*!40000 ALTER TABLE `exp_table` ENABLE KEYS */;
UNLOCK TABLES;

--
-- Table structure for table `spam_db`
--

DROP TABLE IF EXISTS `spam_db`;
/*!40101 SET @saved_cs_client     = @@character_set_client */;
/*!40101 SET character_set_client = utf8mb4 */;
CREATE TABLE `spam_db` (
  `word` varchar(128) NOT NULL DEFAULT '',
  `score` int(11) NOT NULL DEFAULT 0,
  `type` varchar(16) NOT NULL DEFAULT 'SPAM',
  KEY `idx_type` (`type`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_general_ci;
/*!40101 SET character_set_client = @saved_cs_client */;

--
-- Dumping data for table `spam_db`
--

LOCK TABLES `spam_db` WRITE;
/*!40000 ALTER TABLE `spam_db` DISABLE KEYS */;
/*!40000 ALTER TABLE `spam_db` ENABLE KEYS */;
UNLOCK TABLES;

--
-- Dumping routines for database 'srv1_account'
--
/*!40103 SET TIME_ZONE=@OLD_TIME_ZONE */;

/*!40101 SET SQL_MODE=@OLD_SQL_MODE */;
/*!40014 SET FOREIGN_KEY_CHECKS=@OLD_FOREIGN_KEY_CHECKS */;
/*!40014 SET UNIQUE_CHECKS=@OLD_UNIQUE_CHECKS */;
/*!40101 SET CHARACTER_SET_CLIENT=@OLD_CHARACTER_SET_CLIENT */;
/*!40101 SET CHARACTER_SET_RESULTS=@OLD_CHARACTER_SET_RESULTS */;
/*!40101 SET COLLATION_CONNECTION=@OLD_COLLATION_CONNECTION */;
/*!40111 SET SQL_NOTES=@OLD_SQL_NOTES */;

-- Dump completed on 2026-11-27 19:53:50
