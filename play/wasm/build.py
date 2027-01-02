"""Produce a self-contained Vercel project with server-only engine assets.

    python3 play/wasm/build.py                the website, from the files that release.json names
    python3 play/wasm/build.py --stand-ins    the same for tests, without the two files that are not public

networks.py downloads the public files. With --stand-ins champion 5 plays for champion5-plus.bin, and the opening book has
every legal move. Such a build is good for all checks, but not for people: its vercel.json makes every deployment fail.
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent
PLAY = HERE.parent
OUT = HERE / 'target/site'
sys.path.insert(0, str(PLAY))
import library
# Vercel runs this command before it deploys anything, and stops when it fails.
REFUSED = {'buildCommand': 'echo "This build has stand-ins and is only for tests" && exit 1'}


def linked(page):
    """The page with ways to online play and to the count of positions, which only the website has."""
    rows = page.count('</nav>')  # the puzzles have two views, each with its row of links
    assert rows, '</nav>'
    for a, b in [('<a href="/puzzles"', '<a href="/online">Online</a><a href="/puzzles"'), ('</nav>', '<a href="/growth">Growth</a></nav>')]:
        assert page.count(a) == rows, a
        page = page.replace(a, b)
    return page


def build(stand_ins=False):
    release = json.loads((HERE/'release.json').read_text())
    net = PLAY.parent / 'shashki/nets/web-champion.bin'
    book = HERE/'book.json'
    bots = [(net.parent/'bots'/name, digest) for name, digest in release['bots_sha256'].items()]
    files = [(net,release['network_sha256']), (net.parent/'web-endings.bin',release['endings_sha256'])] + bots + [(book,release['book_sha256'])]
    if stand_ins:
        files = [(asset, release['stand_in'].get(asset.name, digest)) for asset, digest in files if asset != book]
    for asset, digest in files:
        if hashlib.sha256(asset.read_bytes()).hexdigest() != digest:
            raise ValueError(f'Unexpected {asset.name} for {release["name"]}')
    # Flags from outside would take the place of those in .cargo/config.toml. Without vector instructions the answers are the
    # same and take ten times as long: on 28 December 2026 that timed out on the server, and no check had seen it.
    own = {k: v for k, v in os.environ.items() if k not in ('RUSTFLAGS', 'CARGO_ENCODED_RUSTFLAGS')}
    subprocess.run(['cargo', '+1.100.1', 'build', '--locked', '--release',
                    '--target', 'wasm32-unknown-unknown'], cwd=HERE, check=True, env=own)
    # What goes to the browser must not name folders of this machine in its messages, wherever this one is. The module that analyses
    # is there twice, see explorer/.cargo/config.toml: these flags take the place of those.
    for crate, features, target in [('composer','','target'), ('explorer','-C target-feature=+simd128,+relaxed-simd ','target'), ('explorer','-C target-feature=+simd128 ','target/plain')]:
        subprocess.run(['cargo', '+1.100.1', 'build', '--locked', '--release', '--target', 'wasm32-unknown-unknown', '--target-dir', target],
                       cwd=HERE/crate, check=True, env=dict(os.environ, RUSTFLAGS=f'{features}--remap-path-prefix={Path.home()}=. --remap-path-prefix={PLAY.parent}=.'))
    shutil.rmtree(OUT/'public', ignore_errors=True)  # all of it is served, so nothing of an older build may stay
    for folder in ('api','public','private'):
        (OUT/folder).mkdir(parents=True, exist_ok=True)
    if stand_ins:  # first of all, in case that the build stops half-way over a real one
        (OUT/'vercel.json').write_text(json.dumps(REFUSED))
    shutil.copyfile(HERE/'target/wasm32-unknown-unknown/release/champion.wasm', OUT/'private/champion.wasm')
    shutil.copyfile(HERE/'game.mjs', OUT/'api/game.mjs')
    for folder, asset in [('public','openings'), ('private','openings'), ('public','women'), ('private','book')]:
        source = book if asset == 'book' else PLAY/f'{asset}.json'
        data = {} if stand_ins and asset == 'book' else json.loads(source.read_text())
        (OUT/folder/f'{asset}.json').write_text(json.dumps(data, separators=(',',':')))
    shutil.copyfile(HERE/'composer/target/wasm32-unknown-unknown/release/composer.wasm', OUT/'public/composer.wasm')
    # The analysis fetches its module and the networks once: the name of each has a part of its hash, so a browser may keep it for good.
    explorer = (PLAY/'explorer.js').read_text()
    assert explorer.count('{{CHAMPION}}') == 1, 'explorer.js: {{CHAMPION}}'
    explorer = explorer.replace('{{CHAMPION}}', release['name'])
    # No server packs a network by itself, and packed they have a fifth less.
    for asset, name, content in [('/explorer.wasm','explorer.wasm',(HERE/'explorer/target/wasm32-unknown-unknown/release/explorer.wasm').read_bytes()),
                                 ('/explorer-plain.wasm','explorer-plain.wasm',(HERE/'explorer/target/plain/wasm32-unknown-unknown/release/explorer.wasm').read_bytes()),
                                 ('/champion.bin','champion.bin.gz',gzip.compress(net.read_bytes(),9,mtime=0)),
                                 ('/champion-endings.bin','champion-endings.bin.gz',gzip.compress((net.parent/'web-endings.bin').read_bytes(),9,mtime=0))]:
        assert explorer.count(f'"{asset}"') == 1, asset
        explorer = explorer.replace(f'"{asset}"', f'"/{name}?{hashlib.sha256(content).hexdigest()[:12]}"')
        (OUT/'public'/name).write_bytes(content)
    (OUT/'public/explorer.js').write_text(explorer)
    (OUT/'public/library').mkdir()
    for name, content in library.files(library.sources()).items():
        (OUT/f'public/library/{name}.json').write_text(json.dumps(content, separators=(',',':')))
    for asset in ('puzzles.html','analysis.html'):
        (OUT/'public'/asset).write_text(linked((PLAY/asset).read_text()))
    for asset in ('style.css','i18n.js','words.js','board.js','rvb.js','gif.js','picture.js','symbols.js','rules.js','known.js','story.js','analysis.js','analysis.css','composer.js','puzzles.js','puzzles.css','library.js','types.js','online.html','online.js','online.css','online.png','growth.html','growth.js'):
        shutil.copyfile(PLAY/asset,OUT/'public'/asset)
    page = (PLAY/'index.html').read_text()
    # The website has no prover: play.py starts it as a program beside the engine.
    for a, b in [('{{OPPONENT}}', release['name'] + (' (stand-ins)' if stand_ins else '') + '</span> · <span>Endgames by principle, no tables'),
                 ('id="prove"', 'id="prove" hidden'), ('id="proving"', 'id="proving" hidden'), ('ms:+$("ms").value', 'nodes:+$("ms").value'),
                 ('TOGETHER=false', 'TOGETHER=true'),
                 # Nor can it read pictures, which Claude does for whoever runs play.py and pays for it.
                 ('PICTURES=true', 'PICTURES=false'), ('Position (text or picture)', 'Position')]:
        assert page.count(a) == 1, a
        page = page.replace(a, b)
    assert page.count('<label>Engine thinks') == 1, '<label>Engine thinks'
    a, b = page.index('<label>Engine thinks'), page.index('</select>',page.index('<label>Engine thinks'))
    page = page[:a]+'''<label>Search nodes<select id="ms"><option value="25000">25,000</option>
      <option value="100000">100,000</option><option value="500000" selected>500,000</option>'''+page[b:]
    (OUT/'public/index.html').write_text(linked(page))
    for asset in ('gif.mjs','online.mjs'):
        shutil.copyfile(HERE/asset, OUT/'api'/asset)
    for asset in ('pen.mjs','letters.json','rooms.mjs','store.mjs','bots.mjs','plain.mjs'):
        shutil.copyfile(HERE/asset, OUT/'private'/asset)
    (OUT/'private/words.mjs').write_text((PLAY/'words.js').read_text() + 'export {WORDS};\n')
    languages = (PLAY/'i18n.js').read_text().partition('// From here on only for pages')[0]
    (OUT/'private/draw.mjs').write_text(languages + ''.join((PLAY/name).read_text() for name in ('words.js','board.js','gif.js'))
                                        + '\nexport const speak = code => { lang = code; };\nexport {film, scenes, painter, readCode, writeCode, WIDTH, HEIGHT, ZOOM};\n')
    config = dict(outputDirectory='public', functions={f'api/{name}.mjs':dict(includeFiles='private/**',maxDuration=most) for name, most in [('game',10),('gif',30),('online',10)]},
                  rewrites=[dict(source='/'+action,destination='/api/game?action='+action) for action in ['state','go','line','moves']]
                  + [dict(source='/puzzles',destination='/puzzles.html'), dict(source='/analysis',destination='/analysis.html'), dict(source='/gif/:code',destination='/api/gif?code=:code'),
                     dict(source='/growth',destination='/growth.html'), dict(source='/online',destination='/online.html'), dict(source='/r/:code',destination='/online.html')]
                  + [dict(source='/online/'+action,destination='/api/online?action='+action) for action in ['lobby','room','player','act']])
    # Vercel compresses JSON by itself, and a browser asks each time whether a file has changed. A part of the puzzles hardly ever
    # does, so it is kept for a day; puzzles.js asks again for one that it misses.
    config['headers'] = [dict(source='/library/:part(\\d+).json', headers=[dict(key='Cache-Control', value='public, max-age=86400')])]
    config['headers'] += [dict(source='/'+name, headers=[dict(key='Cache-Control', value='public, max-age=31536000, immutable')])
                          for name in ('explorer.wasm','explorer-plain.wasm','champion.bin.gz','champion-endings.bin.gz')]
    if stand_ins:
        config = {**REFUSED, **config}
        subprocess.run(['node', HERE/'stand-in-book.mjs'], check=True)
    (OUT/'vercel.json').write_text(json.dumps(config, indent=2))
    print(OUT)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--stand-ins', action='store_true', help='for tests: without the two files that are not public')
    build(parser.parse_args().stand_ins)
