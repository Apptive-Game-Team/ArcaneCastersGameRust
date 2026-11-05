"""Linux 실제 CLI의 COW 분기와 프로세스 수명을 검사합니다."""
import copy
import json
import os
from pathlib import Path
import select
import signal
import subprocess
import tempfile
import time
import unittest


class Engine:
    def __init__(self, binary, data):
        self.process = subprocess.Popen([str(binary), str(data)], stdin=subprocess.PIPE,
                                        stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                        text=True, encoding='utf-8')
        self.root = None

    def send(self, **request):
        self.process.stdin.write(json.dumps(request) + '\n')
        self.process.stdin.flush()

    def receive(self):
        ready, _, _ = select.select([self.process.stdout], [], [], 15)
        if not ready:
            raise TimeoutError('engine did not answer')
        line = self.process.stdout.readline()
        if not line:
            raise RuntimeError('engine exited: ' + self.process.stderr.read())
        return json.loads(line)

    def call(self, compact=False, **request):
        self.send(**request)
        result = self.receive()
        if request['cmd'] in ['reset', 'step', 'observe'] and 'error' not in result:
            self.root = result
        if (not compact and request['cmd'] == 'branch' and 'error' not in result
                and result.get('observation_format') == 'root-static-delta-v1'):
            assert self.root is not None and result['root_token'] == self.root['root_token']
            for state in result['states']:
                for view, root in [(state, self.root), (state['opponent_state'], self.root['opponent_state'])]:
                    for key in ['candidates', 'terrain', 'magic_ids', 'scenario', 'grid_shape',
                                'observation_schema', 'environment_version', 'seed']:
                        assert key not in view
                        view[key] = root[key]
        return result

    def close(self):
        if self.process.poll() is None:
            self.send(cmd='close')
            self.process.wait(timeout=5)
        for stream in [self.process.stdin, self.process.stdout, self.process.stderr]:
            stream.close()


def bare(state):
    return {key: value for key, value in state.items() if key != 'root_token'}


def choose(view):
    return next((i for i, valid in enumerate(view['mask']) if i and valid), 0)


@unittest.skipUnless(os.environ.get('AC_SEARCH_BINARY') and os.environ.get('AC_RULE_DATA'),
                     'explicit Linux binary and public fixture required')
class ForkTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.binary = Path(os.environ['AC_SEARCH_BINARY']).resolve()
        data = json.loads(Path(os.environ['AC_RULE_DATA']).read_text(encoding='utf-8'))
        specs = data['magic_specs']
        units = [s['id'] for s in specs if s['kind'] == 'Spawn'][:5]
        shots = [s['id'] for s in specs if s['kind'] == 'Shot'][:5]
        cls.fixture = tempfile.TemporaryDirectory()
        cls.data = Path(cls.fixture.name) / 'data.json'
        data['scenarios'] = [dict(data['scenarios'][0], deck=units * 3, opponent_deck=shots * 3,
                                  side=side, map=game_map, split='heldout')
                             for game_map in ['Grassland', 'River'] for side in ['left', 'right']]
        cls.data.write_text(json.dumps(data), encoding='utf-8')

    @classmethod
    def tearDownClass(cls):
        cls.fixture.cleanup()

    def test_fork_matches_casts_future_and_independent_reference(self):
        engine, reference = Engine(self.binary, self.data), Engine(self.binary, self.data)
        try:
            self.assertEqual(engine.call(cmd='audit')['search_protocol'], 'fork-branch-v2')
            old_token = None
            for scenario in range(4):
                state = engine.call(cmd='reset', scenario=scenario, seed=313)
                other = reference.call(cmd='reset', scenario=scenario, seed=313)
                self.assertEqual(bare(state), bare(other))
                self.assertNotEqual(state['root_token'], old_token)
                initial_prefabs = {obj['prefab'] for obj in state['objects']}
                active_objects_seen = False
                for step in range(80):
                    root = copy.deepcopy(state)
                    joint = [choose(state), choose(state['opponent_state'])]
                    future = engine.call(cmd='branch', root_token=state['root_token'], actions=[joint])
                    self.assertEqual(future['replayed_steps'], 0)
                    self.assertEqual(future['root_token'], state['root_token'])
                    self.assertNotIn('root', future)
                    self.assertEqual(engine.call(cmd='observe'), root)
                    if step in [0, 15, 40, 70]:
                        self.assertEqual(future, engine.call(cmd='branch', root_token=state['root_token'], actions=[joint]))
                        sibling = engine.call(cmd='branch', root_token=state['root_token'], actions=[[0, 0]])
                        self.assertNotIn('error', sibling)
                        self.assertEqual(engine.call(cmd='observe'), root)
                    state = engine.call(cmd='step', action=joint[0], opponent_action=joint[1])
                    other = reference.call(cmd='step', action=joint[0], opponent_action=joint[1])
                    self.assertNotEqual(state['root_token'], root['root_token'])
                    self.assertEqual(bare(state), future['states'][0])
                    self.assertEqual(bare(state), bare(other))
                    if step == 15 and not state['terminated']:
                        multiple = engine.call(cmd='branch', root_token=state['root_token'], actions=[[0, 0]]*3)
                        self.assertNotIn('error', multiple)
                        for expected in multiple['states']:
                            state = engine.call(cmd='step', action=0, opponent_action=0)
                            other = reference.call(cmd='step', action=0, opponent_action=0)
                            self.assertEqual(bare(state), expected)
                            self.assertEqual(bare(state), bare(other))
                    active_objects_seen |= any(obj['prefab'] not in initial_prefabs for obj in state['objects'])
                    old_token = state['root_token']
                    if state['terminated'] or state['truncated']:
                        break
                self.assertTrue(active_objects_seen, 'fixture must exercise initialized combat objects')
                # reset 이전의 토큰으로 새 상태를 분기할 수 없어야 합니다.
                current = engine.call(cmd='reset', scenario=scenario, seed=314)
                self.assertIn('error', engine.call(cmd='branch', root_token=old_token, actions=[]))
                self.assertEqual(engine.call(cmd='observe'), current)
        finally:
            engine.close()
            reference.close()

    def test_tokens_errors_and_children_are_reaped(self):
        engine = Engine(self.binary, self.data)
        try:
            state = engine.call(cmd='reset', scenario=0, seed=1)
            delta = engine.call(compact=True, cmd='branch', root_token=state['root_token'], actions=[[0, 0]])
            self.assertEqual(delta['observation_format'], 'root-static-delta-v1')
            for view in [delta['states'][0], delta['states'][0]['opponent_state']]:
                self.assertNotIn('candidates', view)
                self.assertNotIn('terrain', view)
                self.assertIn('mask', view)
                self.assertIn('objects', view)
                self.assertIn('policy_state', view)
            for request in [dict(cmd='branch', actions=[]),
                            dict(cmd='branch', root_token=0, actions=[]),
                            dict(cmd='branch', root_token=state['root_token'], actions=[[0, 0]]*9),
                            dict(cmd='branch', root_token=state['root_token'], actions=[[999999, 0]])]:
                self.assertIn('error', engine.call(**request))
                self.assertEqual(engine.call(cmd='observe'), state)
            for _ in range(20):
                self.assertNotIn('error', engine.call(cmd='branch', root_token=state['root_token'], actions=[]))
            children = Path(f'/proc/{engine.process.pid}/task/{engine.process.pid}/children').read_text().strip()
            self.assertEqual(children, '')
        finally:
            engine.close()

    def test_parent_death_stops_owned_child(self):
        engine = Engine(self.binary, self.data)
        child = None
        child_start = None
        try:
            state = engine.call(cmd='reset', scenario=0, seed=1)
            engine.send(cmd='branch', root_token=state['root_token'], actions=[[0, 0]]*8)
            children = Path(f'/proc/{engine.process.pid}/task/{engine.process.pid}/children')
            end = time.monotonic() + 2
            while time.monotonic() < end:
                ids = children.read_text().split()
                if ids:
                    child = int(ids[0])
                    child_start = Path(f'/proc/{child}/stat').read_text().rsplit(')', 1)[1].split()[19]
                    break
                time.sleep(.001)
            self.assertIsNotNone(child, 'branch must be observable before parent termination')
            engine.process.kill()
            engine.process.wait(timeout=5)
            end = time.monotonic() + 2
            while time.monotonic() < end:
                status = Path(f'/proc/{child}/status')
                if not status.exists() or 'State:\tZ' in status.read_text():
                    break
                time.sleep(.01)
            else:
                self.fail('child remained active after owner died')
        finally:
            engine.close()
            if child is not None:
                try:
                    current = Path(f'/proc/{child}/stat').read_text().rsplit(')', 1)[1].split()[19]
                    if current == child_start:
                        os.kill(child, signal.SIGKILL)
                except (ProcessLookupError, FileNotFoundError):
                    pass


if __name__ == '__main__':
    unittest.main(verbosity=2)
