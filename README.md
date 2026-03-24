# auth-system_v1

Daemon V2 기반 인증 모듈. 회원가입 / 로그인 / 비밀번호 변경 / 유저 조회를 제공합니다.

## 구조

```
[ auth-cli ] --(stdin/stdout)--> [ auth-module ] --(PostgreSQL)
```

- **auth-module**: 인증 비즈니스 로직 담당. Daemon V2 SDK 기반.
- **auth-cli**: 커맨드 입력을 모듈에 전달하고 결과를 출력하는 얇은 CLI 래퍼.

## 빌드

```bash
cargo build -p auth-module -p auth-cli
```

## 설정

프로젝트 루트에 `.auth.toml` 생성:

```toml
bin = "./target/debug/auth-module"
db  = "host=/var/run/postgresql user=<user> dbname=<dbname>"
```

DB는 첫 실행 시 테이블이 자동으로 생성됩니다. DB 자체는 미리 만들어야 합니다:

```bash
createdb <dbname>
```

## 사용법

```bash
# 도움말
./target/debug/auth help

# 회원가입
./target/debug/auth register <username> <password>

# 로그인
./target/debug/auth login <username> <password>

# 비밀번호 변경
./target/debug/auth passwd <username> <old_password> <new_password>

# 유저 존재 확인
./target/debug/auth check <username>

# 전체 유저 목록
./target/debug/auth list

# 기간별 유저 목록 (ISO 8601)
./target/debug/auth list --start 2026-01-01T00:00:00Z --end 2026-12-31T23:59:59Z
```

## 커맨드 응답 형식

| 커맨드 | 응답 |
|---|---|
| `register` | `{ "id": "...", "username": "..." }` |
| `login` | `{ "id": "...", "username": "..." }` |
| `passwd` | `{ "username": "..." }` |
| `check` | `{ "exists": true/false }` |
| `list` | `[{ "id": "...", "username": "...", "created_at": "..." }]` |
| `help` | 커맨드 목록 |

## 유효성 검사

- `username`: 4자 이상
- `password`: 4자 이상

## Daemon에 등록

`daemon.yaml`에 등록하면 Controller에서 name만으로 시작 가능:

```yaml
modules:
  - name: auth
    path: /path/to/auth-module
    type: demand
    config:
      database_url: "host=/var/run/postgresql user=<user> dbname=<dbname>"
```
