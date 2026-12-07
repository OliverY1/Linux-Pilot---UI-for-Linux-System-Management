#!/usr/bin/env python3
"""OS-administrator-only grant management for LinuxPilot's existing typed helper.

This is a local console tool. It is never called by the web API and cannot grant
arbitrary shell access. It reads only non-secret account columns from SQLite.
"""
from __future__ import annotations

import argparse
import fcntl
import json
import os
from pathlib import Path
import pwd
import re
import sqlite3
import stat
import subprocess
import sys
import tempfile
import tomllib
import uuid

CONFIG = Path('/etc/linuxpilot/linuxpilot.toml')
POLICY = Path('/etc/linuxpilot/helper.toml')
HELPER_UNIT = 'linuxpilot-helper.service'
PERMISSIONS = (
    'users.create', 'users.modify', 'users.delete', 'groups.manage',
    'permissions.manage', 'processes.manage', 'services.manage',
)
PROTECTED_UNITS = {'dbus.service', 'systemd-logind.service'}


class ConfigurationError(Exception):
    """A safe, actionable local configuration failure."""


def secure_read(path: Path, *, private: bool = False, owner: int = 0) -> bytes:
    """No final symlinks, special files, unsafe ownership, or unbounded reads."""
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, 'rb') as stream:
        metadata = os.fstat(stream.fileno())
        forbidden = 0o077 if private else 0o022
        if (not stat.S_ISREG(metadata.st_mode) or metadata.st_uid != owner
                or metadata.st_mode & forbidden):
            raise ConfigurationError(f'Unsafe ownership or permissions: {path}')
        content = stream.read(65537)
        if len(content) > 65536:
            raise ConfigurationError(f'Configuration exceeds 64 KiB: {path}')
        return content


def safe_ancestors(path: Path) -> None:
    if not path.is_absolute():
        raise ConfigurationError(f'An absolute path is required: {path}')
    for parent in path.parents:
        metadata = parent.lstat()
        if (not stat.S_ISDIR(metadata.st_mode) or metadata.st_uid != 0
                or metadata.st_mode & 0o022):
            raise ConfigurationError(f'Parent must be root-owned and not writable: {parent}')


def valid_service(name: str) -> str:
    if (len(name) > 128 or not re.fullmatch(r'[A-Za-z0-9_@][A-Za-z0-9_@.\-]*\.service', name)
            or name.startswith('linuxpilot') or name in PROTECTED_UNITS):
        raise ConfigurationError(f'Invalid or protected service unit: {name}')
    return name


def validate_policy(policy: dict, api_uid: int) -> None:
    if set(policy) - {'api_uid', 'file_root', 'services', 'grants'}:
        raise ConfigurationError('Unknown helper policy fields; refusing to overwrite them')
    if policy.get('api_uid') != api_uid or api_uid == 0:
        raise ConfigurationError('Helper api_uid must match the unprivileged linuxpilot account')
    if not isinstance(policy.get('file_root'), str):
        raise ConfigurationError('A managed file_root is required')
    services = policy.get('services', [])
    grants = policy.get('grants', [])
    if not isinstance(services, list) or not all(isinstance(s, str) for s in services):
        raise ConfigurationError('Invalid service allowlist')
    for service in services:
        valid_service(service)
    if not isinstance(grants, list):
        raise ConfigurationError('Invalid grants list')
    actors = set()
    for grant in grants:
        if (not isinstance(grant, dict) or set(grant) != {'actor', 'permissions'}
                or not isinstance(grant['actor'], str)
                or not isinstance(grant['permissions'], list)
                or not all(isinstance(p, str) and p in PERMISSIONS for p in grant['permissions'])):
            raise ConfigurationError('Invalid grant or unsupported permission; refusing to change policy')
        try:
            actor = str(uuid.UUID(grant['actor']))
        except ValueError as error:
            raise ConfigurationError('Invalid application actor UUID') from error
        if actor != grant['actor'] or actor in actors:
            raise ConfigurationError('Duplicate or noncanonical actor UUID')
        actors.add(actor)


# Run the read in a separate process with the API identity. Even SQLite WAL/SHM
# side effects then have the correct ownership; the reader cannot regain root.
READ_ACCOUNTS = r"""
import json, sqlite3, sys
from pathlib import Path
c = sqlite3.connect(Path(sys.argv[1]).as_uri() + '?mode=ro', uri=True, timeout=5)
c.row_factory = sqlite3.Row
try:
    c.execute('PRAGMA trusted_schema=OFF')
    c.execute('PRAGMA query_only=ON')
    rows = [dict(r) for r in c.execute(
        'SELECT substr(id,1,37) AS id, substr(username,1,33) AS username, '
        'substr(role_id,1,33) AS role_id, '
        'CASE WHEN disabled=0 THEN 0 ELSE 1 END AS disabled FROM users LIMIT 1001')]
finally:
    c.close()
if len(rows) > 1000:
    raise SystemExit('Account selection exceeds the 1000-account safety limit')
print(json.dumps(rows))
"""


def read_accounts(database: Path, account, *, runner=subprocess.run) -> list[dict]:
    result = runner(
        ['/usr/bin/python3', '-I', '-c', READ_ACCOUNTS, str(database.absolute())],
        user=account.pw_uid, group=account.pw_gid, extra_groups=(), cwd='/',
        env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C.UTF-8'},
        stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=10)
    if result.returncode:
        raise ConfigurationError('Cannot read application accounts as the linuxpilot OS identity. Check setup and database access.')
    if len(result.stdout) > 256 * 1024:
        raise ConfigurationError('Account inventory exceeded its safety limit')
    try:
        rows = json.loads(result.stdout)
    except (ValueError, TypeError) as error:
        raise ConfigurationError('Invalid account inventory') from error
    if not isinstance(rows, list) or len(rows) > 1000:
        raise ConfigurationError('Invalid account inventory')
    return rows


def select_account(rows: list[dict], username: str | None, *, revoke: bool = False) -> dict:
    if not rows:
        raise ConfigurationError(
            'No application account exists. Open LinuxPilot and create the first administrator. '
            'For the installed version, read its setup token locally with '
            '`sudo cat /var/lib/linuxpilot/setup-token`, then run this command again.')
    if username is not None:
        matches = [row for row in rows if row['username'] == username]
    else:
        matches = [row for row in rows if row['role_id'] == 'administrator' and not row['disabled']]
    if len(matches) != 1:
        raise ConfigurationError('Select exactly one existing account using --user USERNAME')
    account = matches[0]
    if not revoke and (account['role_id'] != 'administrator' or account['disabled']):
        raise ConfigurationError('Only an enabled application administrator can receive these grants')
    try:
        actor = str(uuid.UUID(account['id']))
    except (ValueError, TypeError, AttributeError) as error:
        raise ConfigurationError('Invalid application account UUID') from error
    if actor != account['id']:
        raise ConfigurationError('Account UUID is not canonical')
    if not isinstance(account['username'], str) or not re.fullmatch(r'[a-z][a-z0-9_\-]{0,31}', account['username']):
        raise ConfigurationError('Invalid application username')
    return account


def updated_policy(policy: dict, actor: str, services: list[str], *, revoke: bool) -> dict:
    result = {
        'api_uid': policy['api_uid'], 'file_root': policy['file_root'],
        'services': list(policy.get('services', [])),
        'grants': [dict(g) for g in policy.get('grants', []) if g['actor'] != actor],
    }
    if not revoke:
        result['services'] = sorted(set(result['services']) | {valid_service(s) for s in services})
        result['grants'].append({'actor': actor, 'permissions': list(PERMISSIONS)})
    return result


def policy_text(policy: dict) -> bytes:
    # JSON quoted strings/arrays are valid for these TOML basic scalar values.
    # No user string is interpolated as a key or executable argument.
    quote = lambda value: json.dumps(value, ensure_ascii=False)
    lines = ['# Managed by linuxpilot-authorize; web accounts cannot edit this file.',
             f'api_uid = {policy["api_uid"]}', f'file_root = {quote(policy["file_root"])}',
             f'services = {quote(policy["services"])}']
    if not policy['grants']:
        lines.append('grants = []')
    for grant in policy['grants']:
        lines.extend(['', '[[grants]]', f'actor = {quote(grant["actor"])}',
                      f'permissions = {quote(grant["permissions"])}'])
    return ('\n'.join(lines) + '\n').encode()


def acquire_policy_lock(path: Path, *, owner: int = 0) -> int:
    descriptor = os.open(path, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_NONBLOCK, 0o600)
    try:
        metadata = os.fstat(descriptor)
        if not stat.S_ISREG(metadata.st_mode) or metadata.st_uid != owner or metadata.st_mode & 0o077:
            raise ConfigurationError('Unsafe policy lock file')
        try:
            fcntl.flock(descriptor, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise ConfigurationError('Another authorization command is running; try again shortly') from None
        return descriptor
    except BaseException:
        os.close(descriptor)
        raise


def atomic_write(path: Path, content: bytes) -> None:
    descriptor, temporary = tempfile.mkstemp(prefix='.linuxpilot-policy-', dir=path.parent)
    try:
        with os.fdopen(descriptor, 'wb') as output:
            os.fchmod(output.fileno(), 0o600)
            output.write(content)
            output.flush()
            os.fsync(output.fileno())
        os.replace(temporary, path)
        directory = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
        try:
            os.fsync(directory)
        finally:
            os.close(directory)
    finally:
        Path(temporary).unlink(missing_ok=True)


def apply_policy(path: Path, old: bytes, new: bytes, *, revoke: bool, runner=subprocess.run) -> None:
    atomic_write(path, new)
    if revoke:
        return  # The helper reloads grants for every request, including revocation.
    try:
        runner(['/usr/bin/systemctl', '--no-ask-password', 'enable', '--now', HELPER_UNIT],
               check=True, timeout=30, stdin=subprocess.DEVNULL)
        runner(['/usr/bin/systemctl', '--no-ask-password', 'is-active', '--quiet', HELPER_UNIT],
               check=True, timeout=5, stdin=subprocess.DEVNULL)
    except (subprocess.SubprocessError, OSError):
        atomic_write(path, old)
        raise ConfigurationError('Helper activation failed. The previous policy was restored.') from None


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=(
        'Authorize an existing LinuxPilot application administrator for supported root operations. '
        'This local command must be run with sudo; it grants no arbitrary shell access.'))
    parser.add_argument('--user', help='Application username (required if there is more than one administrator)')
    parser.add_argument('--service', action='append', default=[], metavar='NAME.service',
                        help='Extend the shared service allowlist with this exact unit; repeat for additional services')
    parser.add_argument('--revoke', action='store_true', help='Remove this account’s OS grants')
    parser.add_argument('--dry-run', action='store_true', help='Validate and show the change without writing or starting services')
    args = parser.parse_args(argv)
    if os.geteuid() != 0:
        parser.exit(1, 'Run this local OS authorization command with sudo.\n')
    lock = None
    try:
        if args.revoke and args.service:
            raise ConfigurationError('--revoke cannot add service units')
        for path in (CONFIG, POLICY):
            safe_ancestors(path)
        if not args.dry_run:
            lock = acquire_policy_lock(POLICY.with_name('.helper-policy.lock'))
        config = tomllib.loads(secure_read(CONFIG).decode())
        service_account = pwd.getpwnam('linuxpilot')
        api_uid = service_account.pw_uid
        old = secure_read(POLICY, private=True)
        policy = tomllib.loads(old.decode())
        validate_policy(policy, api_uid)
        root = Path(policy['file_root'])
        safe_ancestors(root)
        if not stat.S_ISDIR(root.lstat().st_mode):
            raise ConfigurationError('Managed file root must be a real directory, not a symlink')
        rows = read_accounts(Path(config['data_dir']) / 'linuxpilot.db', service_account)
        account = select_account(rows, args.user, revoke=args.revoke)
        new = updated_policy(policy, account['id'], args.service, revoke=args.revoke)
        validate_policy(new, api_uid)
        payload = policy_text(new)
        if len(payload) > 65536:
            raise ConfigurationError('Updated helper policy would exceed the 64 KiB limit')
        # Verify the serializer preserves the complete reviewed configuration.
        if tomllib.loads(payload.decode()) != new:
            raise ConfigurationError('Policy serialization failed')
        action = 'Revoke' if args.revoke else 'Authorize'
        print(f'{action} application account: {account["username"]} ({account["id"]})')
        print('Permissions:', ', '.join([] if args.revoke else PERMISSIONS))
        print('Allowed services:', ', '.join(new['services']) or '(none; add --service NAME.service)')
        if args.dry_run:
            print('Dry run: no policy or service changes made.')
            return 0
        # Retain a private recovery copy; never replace an existing backup.
        backup = POLICY.with_name(POLICY.name + '.before-' + uuid.uuid4().hex)
        fd = os.open(backup, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
        with os.fdopen(fd, 'wb') as output:
            output.write(old)
            output.flush()
            os.fsync(output.fileno())
        apply_policy(POLICY, old, payload, revoke=args.revoke)
        outcome = f'{action}d actor {account["id"]}' if args.revoke else f'Authorized actor {account["id"]}'
        try:
            subprocess.run(['/usr/bin/logger', '--tag', 'linuxpilot-authorize', '--', outcome], check=False, timeout=5)
        except (OSError, subprocess.SubprocessError):
            print('Warning: policy changed, but writing the system audit message failed.', file=sys.stderr)
        print('Policy updated. Backup:', backup)
        if not args.revoke:
            print('Root helper is active. Web permissions and target safeguards still apply.')
        return 0
    except (ConfigurationError, OSError, sqlite3.Error, tomllib.TOMLDecodeError, KeyError, subprocess.SubprocessError) as error:
        parser.exit(1, str(error) + '\n')
    finally:
        if lock is not None:
            os.close(lock)


if __name__ == '__main__':
    sys.exit(main())
