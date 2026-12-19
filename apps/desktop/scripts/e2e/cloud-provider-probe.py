#!/usr/bin/env python3
"""Real macOS provider probe; operates only on a uniquely named owned scratch site.

Requires Pillow for raster receipts and a compiled cloud-provider-native.swift.
No provider-wide settings, accounts, client files, or existing app processes change.
"""
import argparse
import ctypes
import hashlib
import json
import os
from pathlib import Path
import random
import socket
import subprocess
import threading
import time
import urllib.request
import uuid

from PIL import Image

parser = argparse.ArgumentParser(description=__doc__)
site = parser.add_mutually_exclusive_group(required=True)
site.add_argument('--scratch', type=Path, help='Resume an owned scratch fixture before its final deletion case')
site.add_argument('--provider-root', type=Path, help='Create a fresh fixture beneath this existing cloud root')
parser.add_argument('--binary', type=Path, required=True)
parser.add_argument('--native', type=Path, required=True)
parser.add_argument('--evidence', type=Path, required=True)
parser.add_argument('--port', type=int, required=True)
args = parser.parse_args()
if args.provider_root:
    parent = args.provider_root.resolve(strict=True)
    assert '/Library/CloudStorage/' in str(parent) or '/Library/Mobile Documents/' in str(parent)
    args.scratch = parent/('moss-provider-check-'+time.strftime('%Y%m%d')+'-'+uuid.uuid4().hex[:10])
    args.scratch.mkdir()
    (args.scratch/'.provider-check-owner').write_text(args.scratch.name+'\n')
    (args.scratch/'assets').mkdir()
    (args.scratch/'.moss/theme/nested').mkdir(parents=True)
    rng = random.Random(197)
    Image.frombytes('RGBA',(3000,128),rng.randbytes(3000*128*4)).save(args.scratch/'.moss/theme/grain.png')
    Image.frombytes('RGB',(1500,3000),rng.randbytes(1500*3000*3)).save(args.scratch/'assets/portrait.webp',quality=82)
    (args.scratch/'assets/probe.woff2').write_bytes(rng.randbytes(256*1024))
    (args.scratch/'.moss/theme/nested/panel.html').write_text('<html><head></head><body>provider-theme-probe</body></html>')
    (args.scratch/'.moss/theme/style.css').write_text('body { --provider-probe: 1; }\n')
    (args.scratch/'.moss/config.toml').write_text('version = 6\n')
    (args.scratch/'index.md').write_text('---\ntitle: Provider probe\n---\n\n# Provider probe\n\n![Portrait](assets/portrait.webp)\n\n[Opaque asset](assets/probe.woff2)\n\n<img src="/_moss/theme/grain.png" alt="Theme probe">\n')
    (args.scratch/'notes').mkdir()
    (args.scratch/'notes/entry.md').write_text('# Probe entry\n\nA generated folder index participates.\n')
    for path in [args.scratch/'assets/probe.woff2',args.scratch/'assets/portrait.webp',args.scratch/'.moss/theme/grain.png',args.scratch/'.moss/theme/nested/panel.html']:
        os.utime(path,(time.time()-180,time.time()-180))
root = args.scratch.resolve()
print('Scratch site:',root,flush=True)
assert root.name.startswith('moss-provider-check-')
assert (root/'.provider-check-owner').read_text().strip() == root.name
assert '/Library/CloudStorage/' in str(root) or '/Library/Mobile Documents/' in str(root)
assert args.binary.is_file() and args.native.is_file()
args.evidence.mkdir(parents=True, exist_ok=True)
source_keys = ['assets/probe.woff2', 'assets/portrait.webp', '.moss/theme/grain.png', '.moss/theme/nested/panel.html']
output_keys = ['assets/probe.woff2', 'assets/portrait.webp', '_moss/theme/grain.png', '_moss/theme/nested/panel.html']
build = root/'.moss/build.nosync'
current = build/'current'
env = dict(os.environ, MOSS_LOG_LEVEL='debug', MOSS_SETA_URL='https://staging.mosspub.com', MOSS_PREVIEW_PORT_BASE=str(args.port))
events = (args.evidence/'events.jsonl').open('w')
sample_stop = threading.Event()
tracked = set(source_keys)
tracked_lock = threading.Lock()

def emit(kind, **fields):
    events.write(json.dumps(dict(time=time.time(), kind=kind, **fields), sort_keys=True)+'\n')
    events.flush()

def metadata(path):
    s = os.lstat(path)
    return dict(flags=s.st_flags, dataless=bool(s.st_flags & 0x40000000), size=s.st_size, blocks=s.st_blocks, inode=s.st_ino, mtime_ns=s.st_mtime_ns)

def snapshot(keys):
    return {key:metadata(root/key) for key in keys if (root/key).exists()}

def sample():
    with (args.evidence/'metadata.jsonl').open('w') as stream:
        while not sample_stop.wait(.05):
            with tracked_lock:
                keys = sorted(tracked)
            stream.write(json.dumps(dict(time=time.time(), files=snapshot(keys)))+'\n')
            stream.flush()

def native(mode, key):
    path = root/key
    assert path.resolve().is_relative_to(root)
    result = subprocess.run([str(args.native),mode,str(root),str(path)],capture_output=True,text=True,timeout=20)
    receipt = json.loads(result.stdout)
    emit('native', receipt=receipt, returncode=result.returncode)
    assert result.returncode == 0, receipt
    return receipt

def uploaded(key, timeout=120):
    deadline = time.monotonic()+timeout
    while time.monotonic()<deadline:
        receipt = native('metadata', key)
        if receipt.get('isUploaded') and not receipt.get('isUploading'):
            return
        time.sleep(1)
    raise AssertionError(f'upload not confirmed: {key}')

def evict(keys):
    for key in keys:
        uploaded(key)
        native('evict', key)
    deadline = time.monotonic()+15
    while time.monotonic()<deadline:
        state = snapshot(keys)
        if len(state)==len(keys) and all(s['dataless'] for s in state.values()):
            emit('confirmed_eviction', files=state)
            return
        time.sleep(.1)
    raise AssertionError(f'eviction not confirmed: {state}')

def download(keys):
    for key in keys:
        if metadata(root/key)['dataless']:
            native('download', key)
    deadline = time.monotonic()+15
    while time.monotonic()<deadline:
        state = snapshot(keys)
        if len(state)==len(keys) and all(not s['dataless'] for s in state.values()):
            emit('confirmed_hydration', files=state)
            return
        time.sleep(.25)
    # Request acceptance is not arrival. Keep the actual engine pool alive and
    # let its existing watch sweep discover pending sources; no synthetic read.
    emit('native_download_pending', files=state)
    server,log = start_server('watch-recovery-'+str(time.time_ns()),watch=True)
    try:
        deadline = time.monotonic()+90
        while time.monotonic()<deadline:
            state = snapshot(keys)
            if len(state)==len(keys) and all(not s['dataless'] for s in state.values()):
                emit('watch_confirmed_hydration', files=state)
                return
            assert server.poll() is None, 'watch recovery process exited'
            time.sleep(.25)
        raise AssertionError(f'watch hydration not confirmed: {state}')
    finally:
        stop_server(server,log)

def run_build(phase):
    with (args.evidence/(phase+'.log')).open('w') as log:
        emit('build_start', phase=phase, sources=snapshot(source_keys))
        result = subprocess.run([str(args.binary),'build',str(root),'--no-plugins'],stdout=log,stderr=log,env=env,timeout=180)
        emit('build_end', phase=phase, returncode=result.returncode, sources=snapshot(source_keys))
    assert result.returncode == 0, phase

def digest(data):
    return hashlib.sha256(data).hexdigest()

def manifest():
    return json.loads((build/'hashes.json').read_text())

def outputs(keys):
    return {key:digest((current/key).read_bytes()) for key in keys}

def receipt(phase):
    value = dict(phase=phase, current=str(current.resolve()), outputs=outputs(output_keys), sources=snapshot(source_keys), manifest=manifest())
    (args.evidence/(phase+'.json')).write_text(json.dumps(value,indent=2)+'\n')
    return value

def start_server(phase, watch=False):
    with socket.socket() as available:
        available.bind(('127.0.0.1',args.port))
    log = (args.evidence/(phase+'.log')).open('w')
    command = [str(args.binary),'build',str(root),'--serve','--no-plugins']
    if watch:
        command.append('--watch')
    process = subprocess.Popen(command,stdout=log,stderr=log,env=env)
    try:
        deadline = time.monotonic()+45
        while time.monotonic()<deadline:
            assert process.poll() is None, f'{phase} server exited; see log'
            text = (args.evidence/(phase+'.log')).read_text()
            if f'localhost:{args.port}' in text:
                return process,log
            time.sleep(.1)
        raise AssertionError('server did not announce the reserved port')
    except BaseException:
        stop_server(process,log)
        raise

def stop_server(process, log):
    process.terminate()
    try:
        process.wait(timeout=8)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()
    log.close()

def http_hash(key):
    with urllib.request.urlopen(f'http://localhost:{args.port}/'+key,timeout=10) as response:
        return digest(response.read())

# Match desktop startup without patching the pinned public CLI. Verify actual
# child inheritance; this probe does not claim desktop UI/watcher coverage.
lib = ctypes.CDLL('/usr/lib/libSystem.B.dylib', use_errno=True)
assert lib.setiopolicy_np(3,0,1) == 0
child_policy = subprocess.check_output(['/usr/bin/python3','-c','import ctypes; print(ctypes.CDLL("/usr/lib/libSystem.B.dylib").getiopolicy_np(3,0))'],text=True).strip()
assert child_policy == '1', child_policy
emit('policy', inherited=child_policy, scratch=str(root), binary=str(args.binary), binary_sha256=digest(args.binary.read_bytes()))
worker = threading.Thread(target=sample,daemon=True)
worker.start()
try:
    download(source_keys)
    run_build('baseline')
    baseline = receipt('baseline')
    with Image.open(current/'_moss/theme/grain.png') as image:
        assert image.size == (3000,128)
    assert baseline['outputs']['_moss/theme/grain.png'] == digest((root/'.moss/theme/grain.png').read_bytes())
    with Image.open(current/'assets/portrait.webp') as image:
        assert image.size == (1200,2400), image.size
    server,server_log = start_server('serve-baseline')
    try:
        http_baseline = {key:http_hash(key) for key in output_keys}
        evict(source_keys)
        before = snapshot(source_keys)
        assert outputs(output_keys) == baseline['outputs']
        # Fetch canonical outputs; do not ask a missing image variant to use
        # its original-source fallback, which could request hydration.
        for key in output_keys:
            assert http_hash(key)==http_baseline[key], key
        after = snapshot(source_keys)
        assert all(s['dataless'] for s in before.values()) and all(s['dataless'] for s in after.values())
        emit('served_while_evicted', before=before, after=after, outputs=baseline['outputs'], http_sha256=http_baseline)
    finally:
        stop_server(server,server_log)
    run_build('evicted-warm')
    warm = receipt('evicted-warm')
    assert warm['outputs'] == baseline['outputs']
    for key in [key for key in source_keys if key!='assets/portrait.webp']:
        assert warm['manifest']['sources'][key]['hash'] == baseline['manifest']['sources'][key]['hash']
    assert 'assets/portrait.webp' in warm['manifest']['image_outputs']
    emit('warm_preserved', still_evicted=snapshot(source_keys))
    # Remove availability of cached blobs without deleting manifest/baseline.
    # Both shared and local CAS locations must be checked before claiming a miss.
    download(source_keys)
    cache_keys = []
    for key in ['assets/probe.woff2','.moss/theme/grain.png','.moss/theme/nested/panel.html']:
        oid = manifest()['sources'][key]['hash']
        shared = f'.moss/cache/objects/{oid[:2]}/{oid[2:4]}/{oid}'
        local = f'.moss/build.nosync/cache/local-objects/{oid[:2]}/{oid[2:4]}/{oid}'
        assert (root/shared).is_file(), shared
        assert not (root/local).exists(), f'resident local fallback invalidates cache-miss proof: {local}'
        cache_keys.append(shared)
    with tracked_lock:
        tracked.update(cache_keys)
    evict(cache_keys)
    evict(source_keys)
    emit('cache_unavailable', shared=snapshot(cache_keys), no_local_fallback=True)
    run_build('evicted-cache')
    missing = receipt('evicted-cache')
    assert missing['outputs'] == baseline['outputs']
    for key in ['assets/probe.woff2','.moss/theme/grain.png','.moss/theme/nested/panel.html']:
        assert missing['manifest']['sources'][key]['hash']==baseline['manifest']['sources'][key]['hash']
    emit('cache_eviction_preserved', sources=snapshot(source_keys), blobs=snapshot(cache_keys))
    download(source_keys+cache_keys)
    run_build('recovered')
    assert receipt('recovered')['outputs'] == baseline['outputs']
    # Real edits after confirmed residency must invalidate cached source OIDs.
    opaque = root/'assets/probe.woff2'
    opaque.write_bytes(opaque.read_bytes()+b'\nprovider-probe-edited:'+uuid.uuid4().hex.encode())
    with Image.open(root/'.moss/theme/grain.png') as image:
        edited = image.copy()
    edited.putpixel((0,0),tuple(channel ^ 255 for channel in edited.getpixel((0,0))))
    edited.save(root/'.moss/theme/grain.png')
    (root/'.moss/theme/nested/panel.html').write_text('<html><head></head><body>edited-theme-probe-'+uuid.uuid4().hex+'</body></html>')
    expected = {output:digest((root/source).read_bytes()) for source,output in zip(source_keys,output_keys) if source!='assets/portrait.webp'}
    # Source-cache trust deliberately excludes changes in the manifest's
    # capture second. Age real edits before capture rather than rewriting mtimes.
    time.sleep(1.1)
    run_build('edited')
    edited_receipt = receipt('edited')
    for key,hashed in expected.items():
        assert edited_receipt['outputs'][key] == hashed, key
        assert hashed != baseline['outputs'][key], key
    for source in [key for key in source_keys if key!='assets/portrait.webp']:
        assert edited_receipt['manifest']['sources'][source]['hash'] != baseline['manifest']['sources'][source]['hash'], source
    run_build('edited-warm')
    assert receipt('edited-warm')['outputs'] == edited_receipt['outputs']
    assert '(cache: 3 hits, 0 misses)' in (args.evidence/'edited-warm.log').read_text()
    (root/'.moss/theme/nested/panel.html').unlink()
    run_build('deleted')
    deleted = manifest()
    assert '.moss/theme/nested/panel.html' not in deleted['sources']
    assert '_moss/theme/nested/panel.html' not in deleted['files']
    assert not (current/'_moss/theme/nested/panel.html').exists()
    emit('passed', cases=['confirmed_eviction','served_while_evicted','warm_rebuild','evicted_cache','rehydration','edit','warm_edit','true_delete'])
    print('PASS: real provider eviction, output preservation, cache unavailability, hydration, edits and deletion',flush=True)
finally:
    sample_stop.set()
    worker.join(timeout=2)
    events.close()
