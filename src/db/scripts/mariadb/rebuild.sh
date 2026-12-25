#!/usr/bin/env bash
# =====================================================================================================================
# HyunaSF veritabanını sıfırdan kurar.
#
#   1. hyunasf-db container'ını VERİSİYLE BİRLİKTE siler (docker volume dahil)
#   2. MariaDB'yi yeniden başlatır ve hazır olmasını bekler
#   3. SCRIPT_DIRS içindeki klasörlerde bulunan *.sql dosyalarını sırayla çalıştırır (klasör içinde dosya adına göre)
#   4. Oluşan kullanıcıları ve yetkilerini listeler
#
# Kullanım:  ./rebuild.sh        (onay ister)
#            ./rebuild.sh -y     (onay istemez)
#
# Ayrıntılar: KURULUM.md
# =====================================================================================================================
set -euo pipefail

# Scriptlerin çalışma sırası. Yeni bir şema klasörü eklendiğinde buraya, bağımlı olduğu klasörlerden SONRA eklenir.
SCRIPT_DIRS=(
    _init
    account     # hyn_account
    log         # hyn_log (başka şemaya bağımlı değil)
)

CONTAINER=hyunasf-db
PASSWORD_VARS=(HYN_READ_PASSWORD HYN_AUTH_PASSWORD HYN_SUPER_PASSWORD HYN_GAME_PASSWORD)

cd "$(dirname "$(readlink -f "$0")")"

fail() { echo "HATA: $*" >&2; exit 1; }

# --- .env ------------------------------------------------------------------------------------------------------------
[[ -f .env ]] || fail ".env bulunamadi. Once: cp .env.example .env  (ve parolalari doldurun)"
set -a; source .env; set +a

for var in MARIADB_ROOT_PASSWORD "${PASSWORD_VARS[@]}"; do
    value="${!var:-}"
    [[ -n "$value" ]] || fail "$var .env dosyasinda bos."
    # Karakter kısıtı, parolanın SQL'e tırnak kaçışı gerekmeden güvenle aktarılabilmesi içindir.
    [[ "$value" =~ ^[A-Za-z0-9._-]+$ ]] || fail "$var yalnizca A-Z a-z 0-9 . _ - icerebilir."
done

# --- Onay ------------------------------------------------------------------------------------------------------------
if [[ "${1:-}" != "-y" ]]; then
    read -r -p "'$CONTAINER' veritabani TUM VERISIYLE silinip yeniden kurulacak. Devam? [e/H] " answer
    [[ "$answer" == "e" || "$answer" == "E" ]] || { echo "Iptal edildi."; exit 0; }
fi

# --- Sunucuyu sıfırla ------------------------------------------------------------------------------------------------
echo "==> Sunucu ve verisi siliniyor"
docker compose down --volumes --remove-orphans

echo "==> Sunucu baslatiliyor"
docker compose up -d

echo -n "==> Sunucunun hazir olmasi bekleniyor"
for _ in $(seq 1 60); do
    status=$(docker inspect --format '{{.State.Health.Status}}' "$CONTAINER" 2>/dev/null || echo "yok")
    [[ "$status" == "healthy" ]] && break
    echo -n "."; sleep 2
done
echo
[[ "$status" == "healthy" ]] || fail "Sunucu hazir olmadi (durum: $status). Loglar: docker logs $CONTAINER"

# --- Scriptler -------------------------------------------------------------------------------------------------------
# root parolası komut satırında görünmesin diye ortam değişkeniyle (MYSQL_PWD) aktarılır.
run_sql() {
    MYSQL_PWD="$MARIADB_ROOT_PASSWORD" docker exec -i -e MYSQL_PWD "$CONTAINER" \
        mariadb --user=root --batch --show-warnings "$@"
}

# Her scriptin önüne parolalar oturum değişkeni olarak eklenir (@hyn_read_password ...).
session_preamble() {
    for var in "${PASSWORD_VARS[@]}"; do
        printf "SET @%s = '%s';\n" "${var,,}" "${!var}"
    done
}

for dir in "${SCRIPT_DIRS[@]}"; do
    [[ -d "$dir" ]] || fail "SCRIPT_DIRS icindeki '$dir' klasoru yok."
    shopt -s nullglob
    files=("$dir"/*.sql)
    shopt -u nullglob
    for file in "${files[@]}"; do
        echo "==> $file"
        { session_preamble; cat "$file"; } | run_sql || fail "$file calistirilirken hata olustu."
    done
done

# --- Doğrulama -------------------------------------------------------------------------------------------------------
echo "==> Kullanicilar"
run_sql --table -e "SELECT user, host, plugin FROM mysql.user WHERE user LIKE 'hyn\\_%' ORDER BY user;"

echo "==> Tablolar"
run_sql --table -e "SELECT table_schema, table_name, engine, table_collation FROM information_schema.tables
                    WHERE table_schema LIKE 'hyn\\_%' ORDER BY table_schema, table_name;"

# Parola hash'leri ekrana basılmasın diye "IDENTIFIED BY PASSWORD '...'" kısmı silinir.
echo "==> Yetkiler"
for user in hyn_read hyn_auth hyn_super hyn_game; do
    run_sql --skip-column-names -e "SHOW GRANTS FOR '$user'@'%';" | sed -E "s/ IDENTIFIED BY PASSWORD '[^']*'//"
done

echo "==> Tamamlandi"
