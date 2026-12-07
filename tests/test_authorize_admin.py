"""Safe privilege-tool tests: temporary fixtures and mocked service calls only."""
import importlib.util
import contextlib
import io
import json
import os
from pathlib import Path
import sqlite3
import stat
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest import mock
import uuid

MODULE = Path(__file__).resolve().parents[1] / 'scripts/authorize-admin.py'
spec = importlib.util.spec_from_file_location('authorize_admin', MODULE)
authorize = importlib.util.module_from_spec(spec)
spec.loader.exec_module(authorize)


class AuthorizationTests(unittest.TestCase):
    def setUp(self):
        self.actor = str(uuid.uuid4())
        self.admin = {'id': self.actor, 'username': 'admin', 'role_id': 'administrator', 'disabled': 0}
        self.policy = {'api_uid': 991, 'file_root': '/srv/linuxpilot/files', 'services': [], 'grants': []}

    def test_console_requires_os_root_before_any_configuration_access(self):
        with mock.patch.object(authorize.os, 'geteuid', return_value=1000), \
                mock.patch.object(authorize, 'secure_read') as reader, \
                contextlib.redirect_stderr(io.StringIO()), \
                self.assertRaises(SystemExit) as result:
            authorize.main(['--dry-run'])
        self.assertEqual(result.exception.code, 1)
        reader.assert_not_called()

    def test_concurrent_policy_editors_cannot_lose_revocations(self):
        with tempfile.TemporaryDirectory() as root:
            path = Path(root) / 'policy.lock'
            first = authorize.acquire_policy_lock(path, owner=os.geteuid())
            try:
                with self.assertRaises(authorize.ConfigurationError):
                    authorize.acquire_policy_lock(path, owner=os.geteuid())
            finally:
                os.close(first)
            second = authorize.acquire_policy_lock(path, owner=os.geteuid())
            os.close(second)

    def test_selects_only_enabled_application_administrators(self):
        self.assertEqual(authorize.select_account([self.admin], None)['id'], self.actor)
        for change in ({'role_id': 'viewer'}, {'disabled': 1}):
            with self.assertRaises(authorize.ConfigurationError):
                authorize.select_account([{**self.admin, **change}], 'admin')
        with self.assertRaises(authorize.ConfigurationError):
            authorize.select_account([], None)
        other = {**self.admin, 'id': str(uuid.uuid4()), 'username': 'other'}
        with self.assertRaises(authorize.ConfigurationError):
            authorize.select_account([self.admin, other], None)
        self.assertEqual(authorize.select_account([self.admin, other], 'other')['id'], other['id'])

    def test_revoke_can_remove_grants_for_a_demoted_account(self):
        demoted = {**self.admin, 'role_id': 'viewer', 'disabled': 1}
        self.assertEqual(authorize.select_account([demoted], 'admin', revoke=True)['id'], self.actor)

    def test_rejects_service_injection_and_protected_targets(self):
        for name in ['--help.service', '../ssh.service', 'sshd;id.service', 'linuxpilot.service', 'dbus.service']:
            with self.assertRaises(authorize.ConfigurationError):
                authorize.valid_service(name)
        self.assertEqual(authorize.valid_service('nginx.service'), 'nginx.service')

    def test_policy_roundtrip_preserves_other_grants_and_limits_services(self):
        other = str(uuid.uuid4())
        self.policy['grants'] = [{'actor': other, 'permissions': ['users.create']}]
        changed = authorize.updated_policy(self.policy, self.actor, ['nginx.service'], revoke=False)
        authorize.validate_policy(changed, 991)
        self.assertIn('users.delete', changed['grants'][1]['permissions'])
        self.assertEqual(authorize.tomllib.loads(authorize.policy_text(changed).decode()), changed)
        self.assertEqual(changed['grants'][0], self.policy['grants'][0])
        self.assertEqual(changed['services'], ['nginx.service'])
        revoked = authorize.updated_policy(changed, self.actor, [], revoke=True)
        self.assertEqual(revoked['grants'], self.policy['grants'])
        with self.assertRaises(authorize.ConfigurationError):
            authorize.validate_policy(changed, 0)
        changed['grants'][0]['permissions'].append('shell.root')
        with self.assertRaises(authorize.ConfigurationError):
            authorize.validate_policy(changed, 991)

    def test_reader_uses_isolated_service_identity_and_bounded_columns(self):
        # Execute only the SQLite reader under this test's ordinary identity.
        # No host account, system policy, or service is modified.
        with tempfile.TemporaryDirectory() as root:
            database = Path(root) / 'fixture.db'
            c = sqlite3.connect(database)
            c.execute('CREATE TABLE users(id, username, role_id, disabled, password_hash)')
            c.execute('INSERT INTO users VALUES(?,?,?,?,?)', (self.actor, 'admin', 'administrator', 0, 'PRIVATE_HASH'))
            c.commit()
            c.close()
            result = subprocess.run(['/usr/bin/python3', '-I', '-c', authorize.READ_ACCOUNTS, str(database)],
                                    capture_output=True, text=True, check=True)
            self.assertNotIn('PRIVATE_HASH', result.stdout)
            self.assertEqual(json.loads(result.stdout), [self.admin])
            calls = []
            def runner(command, **kwargs):
                calls.append((command, kwargs))
                return result
            rows = authorize.read_accounts(database, SimpleNamespace(pw_uid=991, pw_gid=991), runner=runner)
            self.assertEqual(rows, [self.admin])
            self.assertEqual(calls[0][1]['user'], 991)
            self.assertEqual(calls[0][1]['group'], 991)
            self.assertEqual(calls[0][1]['extra_groups'], ())
            self.assertIn('-I', calls[0][0])

    def test_activation_failure_restores_policy_and_private_mode(self):
        with tempfile.TemporaryDirectory() as root:
            policy = Path(root) / 'helper.toml'
            old = authorize.policy_text(self.policy)
            authorize.atomic_write(policy, old)
            changed = authorize.policy_text(authorize.updated_policy(self.policy, self.actor, [], revoke=False))
            def fail(command, **kwargs):
                raise subprocess.CalledProcessError(1, command)
            with self.assertRaises(authorize.ConfigurationError):
                authorize.apply_policy(policy, old, changed, revoke=False, runner=fail)
            self.assertEqual(policy.read_bytes(), old)
            self.assertEqual(stat.S_IMODE(policy.stat().st_mode), 0o600)

    def test_activation_and_revoke_use_only_the_helper_unit(self):
        with tempfile.TemporaryDirectory() as root:
            policy = Path(root) / 'helper.toml'
            old = authorize.policy_text(self.policy)
            changed = authorize.policy_text(authorize.updated_policy(self.policy, self.actor, [], revoke=False))
            authorize.atomic_write(policy, old)
            calls = []
            def runner(command, **kwargs):
                calls.append(command)
            authorize.apply_policy(policy, old, changed, revoke=False, runner=runner)
            self.assertEqual(calls, [
                ['/usr/bin/systemctl', '--no-ask-password', 'enable', '--now', 'linuxpilot-helper.service'],
                ['/usr/bin/systemctl', '--no-ask-password', 'is-active', '--quiet', 'linuxpilot-helper.service'],
            ])
            calls.clear()
            authorize.apply_policy(policy, changed, old, revoke=True, runner=runner)
            self.assertEqual(calls, [])
            self.assertEqual(policy.read_bytes(), old)

    def test_file_reader_rejects_symlink_and_world_writable_policy(self):
        with tempfile.TemporaryDirectory() as root:
            policy = Path(root) / 'helper.toml'
            policy.write_text('api_uid=991')
            policy.chmod(0o600)
            self.assertTrue(authorize.secure_read(policy, private=True, owner=os.geteuid()))
            link = Path(root) / 'link'
            link.symlink_to(policy)
            with self.assertRaises(OSError):
                authorize.secure_read(link, private=True, owner=os.geteuid())
            policy.chmod(0o666)
            with self.assertRaises(authorize.ConfigurationError):
                authorize.secure_read(policy, private=True, owner=os.geteuid())
            with self.assertRaises(authorize.ConfigurationError):
                authorize.safe_ancestors(policy)


if __name__ == '__main__':
    unittest.main()
