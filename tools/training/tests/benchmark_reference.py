"""동일 Linux 환경·데이터·경로에서 replay reference와 fork를 비교합니다."""
import argparse
import json
from pathlib import Path
import time

from test_fork_cli import Engine, bare


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--fork', type=Path, required=True)
    parser.add_argument('--reference', type=Path, required=True)
    parser.add_argument('--data', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    fork = Engine(args.fork.resolve(), args.data.resolve())
    replay = Engine(args.reference.resolve(), args.data.resolve())
    rows = []
    try:
        state = fork.call(cmd='reset', scenario=0, seed=2026110507)
        old = replay.call(cmd='reset', scenario=0, seed=2026110507)
        assert bare(state) == old
        for target in [20, 80, 160]:
            while state['steps'] < target:
                state = fork.call(cmd='step', action=0, opponent_action=0)
                old = replay.call(cmd='step', action=0, opponent_action=0)
                assert bare(state) == old
            timings = {}
            for name, engine in [('replay', replay), ('fork', fork)]:
                started = time.perf_counter()
                results = [engine.call(cmd='branch', root_token=state['root_token'], actions=[[0, 0], [0, 0]])
                           for _ in range(4)]
                timings[name] = (time.perf_counter()-started)*1000
                if name == 'replay':
                    expected = results
                else:
                    assert all(actual['states'] == prior['states'] for actual, prior in zip(results, expected))
                assert bare(fork.call(cmd='observe')) == replay.call(cmd='observe')
            rows.append(dict(history_steps=target, four_depth_two_branches_ms=timings,
                             measured_speedup=timings['replay']/timings['fork'], exact_state_match=True))
    finally:
        fork.close()
        replay.close()
    result = dict(scope='same Linux CPU/data/seed/path, quiet state, four depth-two wait branches, no neural inference',
                  reference='v1 e6a630d main.rs with same serde_json float_roundtrip feature',
                  measurements=rows, engines_stopped=fork.process.poll() is not None and replay.process.poll() is not None)
    args.output.write_text(json.dumps(result, indent=2), encoding='utf-8')
    print(json.dumps(result))


if __name__ == '__main__':
    main()
