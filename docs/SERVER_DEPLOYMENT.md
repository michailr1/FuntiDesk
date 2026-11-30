# FuntiDesk Server — M1 deployment

Целевой production hostname M1: `desk.funti.cc`. IP-адрес намеренно не фиксируется в документации: перед live-deploy агент обязан проверить актуальный DNS и фактический хост, чтобы не работать со старым VPS после миграции.

На этом этапе разворачиваются только OSS-компоненты `hbbs` и `hbbr`. Другие будущие сервисы на VM не проектируются.

## Baseline

Server baseline: upstream `1.1.16` (дерево `/server`) с правками FuntiDesk.

**Собственная сборка (ADR-004, с 2026-10-08).** Production запускает `hbbs`/`hbbr`, собранные из `/server`:

- workflow `.github/workflows/server-build.yml` собирает статические бинарники `x86_64-unknown-linux-musl` (Rust 1.90, как upstream), прогоняет `server/tests/tcp_signaling.rs` и публикует GitHub release `funtidesk-server-<коммит>` с `SHA256SUMS`;
- `infra/funtidesk-server/server-release.env` фиксирует тег релиза и SHA256 обоих бинарников — единственный источник версии сервера;
- `scripts/server/build-image.sh` скачивает бинарники, проверяет SHA256 (fail closed) и собирает локальный образ `funtidesk-server:<тег>` (`infra/funtidesk-server/Dockerfile`: `scratch`, как upstream classic image); компиляции на сервере нет;
- `deploy.sh` и `r01-runtime-integration.sh` вызывают `build-image.sh`; `compose.yaml` использует образ с `pull_policy: never`.

Правки относительно upstream: TCP-сигнализация (ADR-004) и отключённая проверка версии — upstream `hbbs` при каждом запуске отправлял на `api.rustdesk.com` ОС, архитектуру и отпечаток машины.

**Откат.** Задеплоить предыдущий коммит из `/opt/funtidesk/DEPLOYED_COMMIT`: до ADR-004 `compose.yaml` указывал upstream image по digest:

```text
ghcr.io/rustdesk/rustdesk-server:1.1.16@sha256:5c5d42feed1c85c54ffebaaf478dc2551e3efbab1b9ea97bc8bed5815f8c1d54
```

Клиенты в TCP-режиме против upstream-сервера не зарегистрируются (ADR-004), поэтому откат сервера означает и возврат клиентов в UDP-режим.

Оба сервиса запускаются с явной проверкой ключа: `hbbs ... -k _` и `hbbr -k _`.
Это не позволяет использовать `hbbr` как keyless public relay. `hbbr` зависит от `hbbs`, чтобы на чистом развёртывании persistent server identity была создана до старта relay. `verify.sh` сверяет ключ, объявленный обоими сервисами, с `id_ed25519.pub`.

## Порты

Для Windows MVP открываем только минимально необходимый набор:

| Port | Proto | Component | Purpose |
|---|---|---|---|
| 21115 | TCP | hbbs | NAT type test |
| 21116 | TCP | hbbs | connection / TCP hole punching |
| 21116 | UDP | hbbs | ID registration / heartbeat |
| 21117 | TCP | hbbr | relay |

`21118/TCP` и `21119/TCP` не публикуются: Web Client не входит в текущий scope.

`21114/TCP` не используется: это Pro/API path.

## Persistent state

Runtime root:

```text
/opt/funtidesk
├── repo
├── server.env
├── data
└── backups
```

Ключи сервера создаются `hbbs` в persistent каталоге `/opt/funtidesk/data`.

Приватный ключ никогда не коммитится в Git.

## Deployment

На VM repository должен находиться в:

```text
/opt/funtidesk/repo
```

Deployment:

```bash
sudo bash /opt/funtidesk/repo/scripts/server/deploy.sh
```

После запуска выполняется `verify.sh`, который проверяет containers, listeners, отсутствие WebSocket ports, наличие persistent server identity и совпадение публичного ключа у `hbbs`/`hbbr`.

## Firewall / SSH

До публичной приёмки агент должен:

1. сохранить работающий SSH-доступ;
2. убедиться, что текущая SSH-сессия стабильна;
3. выполнить `sudo bash scripts/server/apply-firewall.sh`; скрипт определяет фактический SSH port через `sshd -T` либо требует явный `SSH_PORT` и отказывается продолжать, если порт определить нельзя;
4. проверить, что новая SSH-сессия по-прежнему открывается;
5. убедиться, что **для FuntiDesk** опубликованы только минимальные порты 21115–21117;
6. сохранить существующие правила и listeners других сервисов этого хоста (например, web/TLS); FuntiDesk-скрипт не должен закрывать или переопределять их;
7. не открывать для FuntiDesk `21118/21119`.

Изменение SSH root/password policy выполняется только после подтверждения key-based доступа, чтобы исключить lockout.


> **Docker/UFW:** опубликованные Docker-порты проходят через DNAT/FORWARD и не гарантированно ограничиваются правилами UFW INPUT. Поэтому UFW рассматривается как один из слоёв, а `verify.sh` отдельно сверяет фактически опубликованные контейнерами порты с разрешённым списком. Любой лишний published port является ошибкой приёмки.
>
> **Shared-host safety:** `apply-firewall.sh` добавляет только SSH/FuntiDesk allow rules и не меняет глобальные UFW default policies. Если UFW не активен, скрипт по умолчанию отказывается его включать, потому что на хосте могут работать другие сервисы. Включение неактивного UFW требует предварительной инвентаризации listeners/rules и явного `FUNTIDESK_ENABLE_UFW=1`.

## Внешний мониторинг

Workflow `.github/workflows/server-monitor.yml` (с 2026-10-14) каждые 10 минут с runner GitHub — то есть снаружи сервера — проверяет `tcp/21115`, `tcp/21116`, `tcp/21117` на `desk.funti.cc` и ответ сайта по `https`. Сбой засчитывается, только если проверка не прошла три раза подряд (около минуты). Тогда открывается один issue с меткой `server-down` (уведомление владельцу приходит от GitHub), при длительном сбое — не чаще одного комментария в час; после восстановления issue закрывается сам. Сторонних сервисов мониторинга нет.

Ограничения: `udp/21116` (регистрация и heartbeat) этим способом не проверяется; GitHub запускает расписание с задержкой в несколько минут и отключает его, если в репозитории 60 дней нет активности. Запустить проверку вручную: Actions → «Server monitor» → Run workflow.

## Узел подключений ru.funti.cc (ADR-028)

На `ru.funti.cc` работают `hbbs` (сервер ID) и `hbbr` (relay): юниты systemd без Docker (`infra/funtidesk-ru/`), те же закреплённые бинарники, что на desk, компиляции на сервере нет. `hbbs` работает с ключом сервера FuntiDesk, перенесённым с desk, и копией реестра; без этого ключа или с другим юнит не стартует. `hbbr` держит только открытый ключ. `hbbs` и `hbbr` на desk продолжают работать для клиентов, которые знают только desk.

### Бинарники, журнал, пользователь (root, на `ru.funti.cc`)

```bash
git -C /opt/funtidesk/repo pull --ff-only || git clone https://github.com/michailr1/FuntiDesk /opt/funtidesk/repo
cd /opt/funtidesk/repo
git rev-parse HEAD   # записать в PR
source infra/funtidesk-server/server-release.env
tmp=$(mktemp -d)
for bin in hbbs hbbr; do
  curl -fsSL --retry 3 --proto '=https' -o "$tmp/$bin" \
    "https://github.com/michailr1/FuntiDesk/releases/download/$FUNTIDESK_SERVER_RELEASE/$bin"
done
printf '%s  %s\n' "$HBBS_SHA256" "$tmp/hbbs" "$HBBR_SHA256" "$tmp/hbbr" | sha256sum -c -
install -d -m 0755 /opt/funtidesk/bin
install -m 0755 "$tmp/hbbs" "$tmp/hbbr" /opt/funtidesk/bin/
rm -r "$tmp"
install -d -m 0755 /etc/systemd/journald.conf.d
install -m 0644 infra/funtidesk-ru/journald.conf /etc/systemd/journald.conf.d/funtidesk.conf
systemctl restart systemd-journald
id funtidesk >/dev/null 2>&1 || useradd --system --no-create-home --shell /usr/sbin/nologin funtidesk
install -d -m 0700 -o funtidesk -g funtidesk /opt/funtidesk/data
```

Несовпадение SHA256 останавливает установку до замены бинарника.

### Перенос ключа и реестра с desk (один раз)

Ключ сервера — секрет: не выводить его в терминал, логи, PR и чат; копировать только между серверами.

1. На desk — согласованная копия реестра без остановки `hbbs` и ключ во временный каталог `0700`:
   ```bash
   d=$(mktemp -d); chmod 700 "$d"
   python3 -I -c 'import sqlite3,sys; s=sqlite3.connect(sys.argv[1]); t=sqlite3.connect(sys.argv[2]); s.backup(t); t.close()' \
     /opt/funtidesk/data/db_v2.sqlite3 "$d/db_v2.sqlite3"
   cp /opt/funtidesk/data/id_ed25519 /opt/funtidesk/data/id_ed25519.pub "$d/"
   ```
2. Передать три файла на `ru.funti.cc` в `/opt/funtidesk/data/` по SSH (соединение открывается со стороны desk или третьего хоста за пределами РФ), затем на ru:
   ```bash
   chown funtidesk:funtidesk /opt/funtidesk/data/*
   chmod 600 /opt/funtidesk/data/id_ed25519 /opt/funtidesk/data/db_v2.sqlite3
   chmod 644 /opt/funtidesk/data/id_ed25519.pub
   grep -Fqx 2R3kWM1HR3BMoz3EB6KDmv5SjOKrDEVdrZXRcFWaDg4= /opt/funtidesk/data/id_ed25519.pub
   ```
3. На desk удалить временный каталог: `rm -r "$d"`.

### Запуск и обновление

```bash
cd /opt/funtidesk/repo
install -m 0644 infra/funtidesk-ru/funtidesk-hbbs.service infra/funtidesk-ru/funtidesk-hbbr.service /etc/systemd/system/
systemctl daemon-reload
systemctl enable --now funtidesk-hbbs funtidesk-hbbr
systemctl restart funtidesk-hbbs funtidesk-hbbr   # при обновлении
```

Проверка:

- `systemctl is-active funtidesk-hbbs funtidesk-hbbr` — оба `active`;
- в журнале обоих сервисов `Key: 2R3kWM1HR3BMoz3EB6KDmv5SjOKrDEVdrZXRcFWaDg4=`;
- снаружи открыты `tcp/21115`, `tcp/21116`, `udp/21116`, `tcp/21117`; `21118` и `21119` (WebSocket) снаружи не доступны;
- клиент с поддержкой ADR-028 регистрируется на ru, сеанс через relay `ru.funti.cc` между двумя такими клиентами.

Откат: `systemctl disable --now funtidesk-hbbs funtidesk-hbbr`; клиенты с ADR-028 уходят на desk, остальные его и не покидали. Ключ сервера на ru после отката удалить вместе с `/opt/funtidesk/data`. Полное удаление — дополнительно удалить юниты, `/opt/funtidesk/bin/hbbs`, `/opt/funtidesk/bin/hbbr` и `/etc/systemd/journald.conf.d/funtidesk.conf`, затем `systemctl daemon-reload`.

## Backup

`scripts/server/backup.sh` создаёт зашифрованный `age`-артефакт persistent `data` и SHA-256 sidecar; plaintext archive не сохраняется как backup-артефакт.

Минимум для M1:

- создать backup после генерации server identity;
- выполнить `restore-check.sh`;
- скопировать backup **off-host** в разрешённое проектом хранилище;
- не удалять единственную копию server private key.

## Фактическая приёмка M1

Этот раздел заполняется только данными, снятыми с production-хоста после успешного deploy/verify; значения не должны подставляться из локальной конфигурации или предположений.

- Дата приёмки: _pending live acceptance_
- Развёрнутый commit: _pending; источник — `/opt/funtidesk/DEPLOYED_COMMIT`_
- Image digest: `sha256:5c5d42feed1c85c54ffebaaf478dc2551e3efbab1b9ea97bc8bed5815f8c1d54`
- `PUBLIC_KEY`: _pending live verification_
- `verify.sh`: _pending live output_
- `restore-check.sh`: _pending R-03 acceptance_
- Off-host backup: _pending confirmation; location recorded without secrets_
- External port check: _pending; record source host and result_

`deploy.sh` refuses production deployment when the repository has staged, unstaged, or untracked changes. On success it prints the exact Git commit and records it in `/opt/funtidesk/DEPLOYED_COMMIT`.

## Acceptance

Перед заполнением factual acceptance на production-хосте запустить `sudo bash scripts/server/acceptance-report.sh`. Скрипт read-only: он повторно вызывает `verify.sh`, сверяет `DEPLOYED_COMMIT` с текущим HEAD, фиксирует `PUBLIC_KEY` и image ID обоих сервисов. Внешнюю достижимость портов и наличие off-host backup проверять отдельно с другого хоста.


M1 считается готовым, когда подтверждены:

- `hbbs` и `hbbr` running;
- оба сервиса используют одну persistent server identity и key verification;
- listeners только на минимальных RustDesk ports;
- public key получен и сохранён для последующего client binding;
- server identity переживает container restart/recreate;
- backup создан;
- backup проходит restore-check;
- firewall применён без потери SSH;
- нет зависимости от публичных RustDesk rendezvous/relay.

Client security binding выполняется позже в M2.


### Encrypted server backup (R-03)

Production backup is encrypted with `age` before it becomes a persistent/off-host artifact. The repository does not contain the owner's private age identity.

Before running `backup.sh`, set `AGE_RECIPIENT` to the owner's age public recipient (for example `age1...`). The script creates only `*.tar.gz.age` plus its SHA-256 sidecar; the plaintext tar archive exists only as a temporary file and is deleted before success is reported.

Restore verification requires the owner's private age identity via `AGE_IDENTITY_FILE`. It verifies the encrypted artifact SHA-256, decrypts into a temporary directory, validates server-key encoding and decoded sizes (64-byte private value, 32-byte public value), and requires the final 32 bytes of the private key to equal the public key. `EXPECTED_PUBLIC_KEY` can additionally pin the expected production server identity.

Clean restore procedure:

1. Install `age` on the clean VM/container.
2. Copy the encrypted backup, its `.sha256` sidecar, and the owner's age identity using an approved secure channel.
3. Run `AGE_IDENTITY_FILE=/secure/path/owner.agekey EXPECTED_PUBLIC_KEY='<recorded public server key>' scripts/server/restore-check.sh <archive.tar.gz.age>`.
4. Only after `RESTORE_CHECK_OK=true`, decrypt the archive into a temporary location and restore `data/` under `/opt/funtidesk`.
5. Ensure `id_ed25519` is mode `600`, then run the normal deploy/verify.
6. Confirm both `hbbs` and `hbbr` report the recorded `PUBLIC_KEY`.
7. Delete temporary plaintext material immediately.

The repository self-test exercises `age` key generation, encrypted `backup.sh`, SHA-256 verification, `restore-check.sh` decryption, expected-public-key verification, tampering rejection, plaintext-artifact absence and mismatched server key-pair rejection. A real clean-environment restore with the **production** identity remains a live acceptance item and must be recorded in the factual M1 acceptance section.
