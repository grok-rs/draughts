import io
import tarfile
from pathlib import Path

import tablefree


def test_no_external_data_or_models_in_bootstrap():
    with tarfile.open(fileobj=io.BytesIO(tablefree.bundle())) as tar:
        names = tar.getnames()
        assert 'lab/recipe.py' in names
        assert 'lab/selfplay/src/generate.rs' in names
        assert all(Path(p).suffix in ('.py', '.rs', '.lock', '.toml') for p in names)
        assert all('nets' not in Path(p).parts and 'db' not in Path(p).parts for p in names)


def test_independent_selfplay():
    for generation in range(len(tablefree.ROUNDS)):
        net = Path(f'tablefree-{generation}.bin') if generation else None
        cmd = tablefree.generate('selfplay', 'records.bin', 4, generation, net)
        assert '--tables' not in cmd and '--starts' not in cmd
        if generation:
            assert cmd[cmd.index('--network')+1] == str(net)
        else:
            assert '--network' not in cmd
