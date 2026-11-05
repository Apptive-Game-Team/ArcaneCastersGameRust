"""동일한 분기 예산을 이력 길이별로 측정하며 상태 보존을 확인합니다."""
import argparse
import json
from pathlib import Path
import statistics
import time

from test_fork_cli import Engine


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, required=True)
    parser.add_argument('--data', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    engine = Engine(args.binary.resolve(), args.data.resolve())
    rows = []
    try:
        audit = engine.call(cmd='audit')
        assert audit['branch_backend'] == 'fork'
        state = engine.call(cmd='reset', scenario=0, seed=2026110507)
        for target in [20, 80, 160]:
            while state['steps'] < target:
                state = engine.call(cmd='step', action=0, opponent_action=0)
            samples = []
            for _ in range(3):
                started = time.perf_counter()
                for _ in range(4):
                    response = engine.call(cmd='branch', root_token=state['root_token'], actions=[[0, 0], [0, 0]])
                    assert response['replayed_steps'] == 0
                    assert response['root_token'] == state['root_token']
                    assert len(response['states']) == 2
                samples.append((time.perf_counter()-started)*1000)
                assert engine.call(cmd='observe') == state
            rows.append(dict(history_steps=target, four_depth_two_branches_ms=samples,
                             median_ms=statistics.median(samples), replayed_steps=0))
    finally:
        engine.close()
    result = dict(audit=audit, scope='quiet state, four depth-two wait branches, no neural inference',
                  measurements=rows, engine_stopped=engine.process.poll() is not None)
    args.output.write_text(json.dumps(result, indent=2), encoding='utf-8')
    print(json.dumps(result))


if __name__ == '__main__':
    main()
