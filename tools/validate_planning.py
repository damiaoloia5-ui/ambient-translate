"""Validate portable planning artifacts; legacy access is explicit and read-only."""
from pathlib import Path
from datetime import datetime, timezone
import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import uuid
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
DOCS = ROOT / 'docs'
VERSION = '1.1.1'
errors = []
checks = {}

def require(condition, message):
    if not condition:
        errors.append(message)

def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()

def data(path):
    return json.loads((ROOT / path).read_text(encoding='utf-8-sig'))

def git(path, *args):
    try:
        p = subprocess.run(['git', '-C', str(path), *args], capture_output=True,
                           encoding='utf-8', errors='replace', timeout=30,
                           env={**os.environ, 'GIT_OPTIONAL_LOCKS':'0'})
        return p.stdout.strip() if p.returncode == 0 else None
    except (OSError, subprocess.TimeoutExpired):
        return None

def validate_artifacts():
    expected = [
        '00-project-charter.md', '01-legacy-audit.md', '02-product-requirements.md',
        '03-system-architecture.md', '04-technology-research.md',
        '05-translation-segment-contract.md', '06-translation-decision-engine.md',
        '07-web-translation-plan.md', '08-windows-plan.md', '09-live-subtitle-plan.md',
        '10-android-plan.md', '11-ios-plan.md', '12-ai-model-strategy.md',
        '13-license-matrix.md', '14-security-privacy.md', '15-testing-strategy.md',
        '16-performance-benchmarks.md', '17-roadmap.md', '18-risk-register.md',
        '19-release-strategy.md', 'ZCODE_EXECUTION_PLAN.md',
        'ARCHITECTURE_DECISION_SUMMARY.md', 'PLANNING_CONSISTENCY_REVIEW.md',
        'requirements-traceability.md', 'research-sources.md', 'PLANNING_COMPLETION_REPORT.md',
    ]
    for name in expected:
        require((DOCS / name).is_file(), f'Missing required document: {name}')
    require((ROOT / 'README.md').is_file(), 'Missing README')
    require((ROOT / 'LICENSE_MATRIX.md').is_file(), 'Missing license entrypoint')
    checks['required_documents'] = len(expected) + 2

    markdown_files = list(DOCS.rglob('*.md')) + [ROOT / 'README.md', ROOT / 'LICENSE_MATRIX.md', ROOT / 'tests/golden/README.md', ROOT / 'research/README.md']
    local_links = 0
    for path in markdown_files:
        if not path.exists():
            continue
        text = path.read_text(encoding='utf-8-sig')
        require(text.count('```') % 2 == 0, f'Unbalanced code fence: {path.name}')
        require(not re.search(r'TODO\s*:\s*later|TBD|待补充', text, re.I), f'Unresolved placeholder: {path.name}')
        for target in re.findall(r'(?<!!)\[[^\]]+\]\(([^)]+)\)', text):
            target = target.strip('<>').split('#')[0]
            if not target or re.match(r'^[a-zA-Z][\w+.-]*:', target):
                continue
            local_links += 1
            require((path.parent / target).resolve().is_relative_to(ROOT) and (path.parent / target).resolve().exists(), f'Broken link in {path.name}: {target}')
    checks['local_links_checked'] = local_links
    checks['markdown_files_checked'] = len(markdown_files)

    plan = (DOCS / 'ZCODE_EXECUTION_PLAN.md').read_text(encoding='utf-8')
    phase_parts = re.split(r'^## Phase (\d+) — ', plan, flags=re.M)
    numbers = [int(phase_parts[i]) for i in range(1, len(phase_parts), 2)]
    require(numbers == list(range(14)), 'Plan must contain Phase 0 through 13 exactly once in order')
    headings = ['Goal', 'Prerequisites / Entry Conditions', 'Files / modules involved',
                'Implementation tasks', 'Architecture rules', 'Tests', 'Manual tests',
                'Performance tests', 'Security checks', 'Acceptance Gate / Exit Gate',
                'Failure handling / Fallback', 'Deliverables / Artifacts', 'Known Risks / Next step']
    for i in range(1, len(phase_parts), 2):
        phase, body = phase_parts[i], phase_parts[i + 1]
        for heading in headings:
            require(body.count(f'### {heading}\n') == 1, f'Phase {phase} missing/duplicate {heading}')
        require(len(re.findall(r'^- P\d+\.\d+', body, re.M)) >= 4, f'Phase {phase}: insufficient bounded tasks')
    checks['phases_checked'] = len(numbers)
    checks['phase_fields_checked'] = len(numbers) * len(headings)

    adrs = sorted((DOCS / 'adr').glob('ADR-*.md'))
    require(len(adrs) >= 10, 'Fewer than 10 ADRs')
    for adr in adrs:
        text = adr.read_text(encoding='utf-8')
        for field in ['Context', 'Options', 'Decision', 'Reasons', 'Trade-offs', 'Risks', 'Fallback']:
            require(f'## {field}\n' in text, f'{adr.name} missing {field}')
    checks['adrs_checked'] = len(adrs)

    trace = (DOCS / 'requirements-traceability.md').read_text(encoding='utf-8')
    req_ids = [int(n) for n in re.findall(r'^\| (\d+) \|', trace, re.M)]
    require(req_ids == list(range(70)), 'Request sections 0..69 must be mapped exactly once')
    request = (ROOT / 'research/evidence/user-request.md').read_text(encoding='utf-8-sig')
    original_ids = [int(n) for n in re.findall(r'^# (\d+)\.', request, re.M)]
    require(original_ids == req_ids, 'Requirement mapping does not match actual supplied request headings')
    checks['requirements_mapped'] = len(req_ids)

    rows = [json.loads(line) for line in (ROOT / 'tests/golden/segments.seed.jsonl').read_text(encoding='utf-8').splitlines() if line.strip()]
    require(len({r['id'] for r in rows}) == len(rows), 'Duplicate golden IDs')
    span_count = 0
    for row in rows:
        require(row['expectedAction'] in ['SHOULD_TRANSLATE', 'SHOULD_NOT_TRANSLATE', 'PARTIAL_TRANSLATE'], f"Bad action: {row['id']}")
        raw = row['rawText'].encode('utf-8')
        last_end = 0
        for span in sorted(row['expectedProtectedSpans'], key=lambda s: s['startByte']):
            a, b = span['startByte'], span['endByte']
            require(0 <= a < b <= len(raw) and a >= last_end, f"Bad/overlapping offsets: {row['id']}")
            require(raw[a:b] == span['original'].encode('utf-8'), f"Span byte mismatch: {row['id']}")
            try:
                raw[:a].decode('utf-8'); raw[:b].decode('utf-8')
            except UnicodeDecodeError:
                errors.append(f"Non-character boundary: {row['id']}")
            last_end = b
            span_count += 1
        if row['expectedAction'] == 'PARTIAL_TRANSLATE':
            require(bool(row['expectedProtectedSpans']), f"Missing partial spans: {row['id']}")
    manifest = json.loads((ROOT / 'tests/golden/corpus-manifest.json').read_text(encoding='utf-8'))
    sequences = json.loads((ROOT / 'tests/golden/subtitle-sequences.json').read_text(encoding='utf-8'))
    require(manifest['segmentCount'] == len(rows), 'Golden manifest count mismatch')
    require(manifest['subtitleSequenceCount'] == len(sequences['cases']), 'Subtitle manifest mismatch')
    require(len(manifest['audio']['requiredCategories']) == 11, 'Audio categories incomplete')
    checks.update(golden_segments=len(rows), protected_spans=span_count, subtitle_sequences=len(sequences['cases']), audio_categories=11)


def validate_metadata():
    trace = (DOCS / 'requirements-traceability.md').read_text(encoding='utf-8')
    revisions = re.findall(r'^\| ([A-I]) \|', trace, re.M)
    request = (ROOT / 'research/evidence/planning-1.1-user-request.md').read_text(encoding='utf-8-sig')
    require(revisions == re.findall(r'^# ([A-I])\.', request, re.M) == list('ABCDEFGHI'), 'Revision mapping must cover A..I exactly once')
    research = (DOCS / 'research-sources.md').read_text(encoding='utf-8-sig')
    ids = re.findall(r'^\| (R\d+) \|', research, re.M)
    require(ids == [f'R{i:02d}' for i in range(1,43)], 'Research source metadata R01..R42 incomplete')
    require(bool(re.search(r'\d{4}-\d{2}-\d{2}', research)), 'Research checkedAt missing')
    for line in research.splitlines():
        if re.match(r'^\| R\d+', line):
            require(bool(re.search(r'\]\(https://[^)]+\)', line)), 'Research source URL missing')
    licenses = (DOCS / '13-license-matrix.md').read_text(encoding='utf-8-sig')
    columns = ['Name','Version / 状态','License','Commercial use','Redistribution','Modification','Model redistribution','Attribution','Risk / Decision']
    require('| ' + ' | '.join(columns) + ' |' in licenses, 'License metadata columns incomplete')
    rows = [s for s in licenses.splitlines() if s.startswith('| ')][1:]
    require(len(rows) >= 30, 'License matrix incomplete')
    for row in rows:
        require(len(row.split('|')[1:-1]) == 9 and all(x.strip() for x in row.split('|')[1:-1]), 'License row metadata incomplete')
    require('UNKNOWN' in licenses and 'HOLD' in licenses and 'EXCLUDE from commercial product' in licenses, 'License HOLD/NC policy missing')
    require(bool(re.search(r'\d{4}-\d{2}-\d{2}', licenses)), 'License checkedAt missing')
    catalog = data('research/evidence/evidence-catalog-planning-1.0.json')
    expected = {'research/evidence/'+n for n in ['planning-validation.json','delivery-manifest.json','user-request.md',
                'legacy-source-before.json','legacy-tests.trx','legacy-test-output.txt','legacy-tests-verified.trx','legacy-test-verified.txt']}
    entries = catalog['files']
    require({e['path'] for e in entries} == expected and len(entries) == len(expected), 'Historical evidence catalog incomplete')
    for entry in entries:
        path = (ROOT / entry['path']).resolve()
        require(path.is_relative_to(ROOT) and path.is_file(), 'Historical evidence missing or outside package')
        if path.is_relative_to(ROOT) and path.is_file():
            require(path.stat().st_size == entry['bytes'] and digest(path) == entry['sha256'], f"Historical evidence hash mismatch: {entry['path']}")
    require(data('research/evidence/planning-validation.json')['status'] == 'PASS', 'Historical Planning 1.0 PASS evidence missing')
    sequences = data('tests/golden/subtitle-sequences.json')
    guards = {'S1-negation':('oldPartialAfterFinal','DROP'), 'S2-source-change':('renderedOldResults',0),
              'S3-reordered-provider':('lastAcceptedRevision',2), 'S4-no-audio':('diagnosis','NO_AUDIO_OR_UNKNOWN'),
              'S5-late-refine':('resurrectExpiredSubtitle',False), 'S6-stop':('bufferConsumptionAfterStop',False),
              'S7-duplicate-final':('acceptedFinalCount',1), 'S8-overload':('silentSentenceLoss',False)}
    require(sequences['version'] == 'seed-v1' and bool(sequences['provenance']), 'Subtitle metadata incomplete')
    cases = sequences['cases']
    require(len(cases) == 8 and {c['id'] for c in cases} == set(guards), 'Subtitle case IDs incomplete/duplicate')
    kinds = {'PARTIAL','FINAL','SOURCE_CHANGED','TRANSLATION_RESULT','PCM_SILENCE','DISPLAY_EXPIRED','REFINED','LISTENING','PERMISSION_REVOKED','BACKLOG'}
    for case in cases:
        key, value = guards[case['id']]
        require(case['expected'].get(key) == value, f"Subtitle guard changed: {case['id']}")
        require(bool(case['events']) and all(e.get('kind') in kinds for e in case['events']), f"Invalid subtitle events: {case['id']}")
    checks.update(revisions_mapped=len(revisions), research_sources=len(ids), license_rows=len(rows), historical_evidence_hashes=len(entries))

def engineering_readiness(dag, node, statuses):
    """Planning dependency evaluation only; READY is never release approval."""
    required = set()
    def visit(current, trail=()):
        if current in trail:
            raise ValueError('Dependency cycle')
        for parent in dag['engineering'][current] + dag.get('entryPrerequisites', {}).get(current, []):
            required.add(parent)
            if parent in dag['engineering']:
                visit(parent, (*trail, current))
    visit(node)
    blockers = {key: statuses.get(key, 'NOT_RUN') for key in sorted(required) if statuses.get(key) != 'PASS'}
    return {'status': 'NOT_READY' if blockers else 'READY', 'blockers': blockers}

def validate_dependencies():
    dag = data('docs/execution-dependencies.json')
    graph = dag['engineering']
    def ancestors(node, trail=()):
        if node in trail:
            raise ValueError('Dependency cycle')
        result = set()
        for parent in graph[node]:
            result.add(parent)
            result.update(ancestors(parent, (*trail,node)))
        return result
    for node in graph:
        ancestors(node)
    must = {'P0':[], 'P1':['P0'], 'P2':['P1'], 'P3-DOM':['P2'], 'P3':['P3-DOM'],
            'P4':['P2','P3-DOM'], 'P5':['P4'], 'P6':['P4','P2'], 'P7A-Mobile':['P2'],
            'P7A':['P2','P7A-Mobile'], 'P7B':['P2','P7A'], 'P7C':['P3'],
            'P8':['P2','P7A-Mobile'], 'P9':['P8'], 'P10':['P9'], 'P11':['P2','P3-DOM']}
    require(graph == must, 'Dependency DAG differs from approved engineering prerequisites')
    require(dag['version'] == 'planning-1.1.1', 'Dependency version must be planning-1.1.1')
    require(dag.get('entryPrerequisites') == {'P6':['P6-ASR-VAD-RUNTIME-MODEL-LICENSE','P6-AUDIO-CORPUS']}, 'P6 runtime/model/license/audio corpus prerequisites missing')
    require('P3' not in ancestors('P4'), 'Full Web Gate incorrectly blocks Windows Foundation')
    require('P5' not in ancestors('P6') and 'P6' not in ancestors('P5'), 'Windows screen/subtitle branches are not independent')
    require(not {'P7C','P7D','P6'} & ancestors('P8'), 'Unrelated desktop blocker reaches Android')
    require(not {'P8','P9','P10','P7C','P7D'} & ancestors('P11'), 'Unrelated platform blocker reaches iOS')
    expected = {'Windows':['P5','P6','P7A','P7B'], 'ChromeEdge':['P3','P7A','P7B'],
                'Firefox':['P7C','P7A','P7B'], 'Android':['P10','P7A-Mobile'], 'iOSSafari':['P11']}
    require(set(dag['release']) == {f'P12-{p}' for p in expected}, 'Per-platform release gates incomplete')
    for platform, deps in expected.items():
        gate = dag['release'][f'P12-{platform}']
        require(gate['engineeringPrerequisites'] == deps, f'Release dependency mismatch: {platform}')
        quality = f'P7D-{platform}' if platform in ['Windows','ChromeEdge','Firefox'] else f'{platform}-HumanQuality'
        require(gate['qualityGate'] == quality, f'Human release quality gate missing: {platform}')
        require(set(gate['requiredEvidence']) == {'protection','privacy','real-device-or-browser','performance','license','signing','supply-chain','install-upgrade-uninstall'}, f'Release evidence weakened: {platform}')
    require(dag['hardening'] == {f'P13-{p}':f'P12-{p}' for p in expected}, 'Hardening is not per-platform')
    require(dag['aggregateGate'] == 'only-on-explicit-unified-release-selection', 'Unexpected aggregate release barrier')
    require(dag['releaseStatuses'] == ['READY_TO_REVIEW','BLOCKED_EXTERNAL','NOT_READY'], 'Invalid release statuses')
    require(dag['engineeringStatuses'] == ['PASS','FAIL','BLOCKED_EXTERNAL','NOT_RUN'], 'Invalid engineering statuses')
    plan = (DOCS / 'ZCODE_EXECUTION_PLAN.md').read_text(encoding='utf-8')
    for phrase in ['从Phase0顺序开始','P7 PASS；Android','P10 PASS；可用Mac','未过不得自动推进']:
        require(phrase not in plan, f'Obsolete linear barrier: {phrase}')
    require('native messaging兼容接口' not in (DOCS / '11-ios-plan.md').read_text(encoding='utf-8'), 'Safari incorrectly reuses Chrome transport')
    checks.update(engineering_nodes=len(graph), per_platform_release_gates=5, dependency_dag='ACYCLIC_AND_SCOPE_ISOLATED')

def validate_workspace(legacy):
    baseline = data('research/evidence/evidence-catalog-planning-1.0.json')['legacyBaseline']
    # Check identity once, before attempting source reads at a caller-supplied path.
    top = git(legacy, 'rev-parse', '--show-toplevel') if legacy.is_dir() else None
    if not top or Path(top).resolve() != legacy or git(legacy,'rev-parse','HEAD') != baseline['head']:
        errors.append('LEGACY_ROOT_INVALID: expected repository root/HEAD identity not found')
        return
    files = data('research/evidence/legacy-source-before.json')
    def snapshot():
        hashes = {}
        for entry in files:
            path = (legacy / entry['path']).resolve()
            hashes[entry['path']] = digest(path) if path.is_relative_to(legacy) and path.is_file() else None
        return {'head':git(legacy,'rev-parse','HEAD'), 'branch':git(legacy,'branch','--show-current'),
                'status':git(legacy,'status','--porcelain=v1','--untracked-files=all'), 'hashes':hashes}
    before = snapshot()
    require(before['hashes'] == {e['path']:e['sha256'].lower() for e in files}, 'LEGACY_WORKSPACE_CHANGED: source hashes differ from audited baseline')
    require(before['branch'] == baseline['branch'] and before['status'] == baseline['statusPorcelain'], 'LEGACY_WORKSPACE_CHANGED: Git branch/status differs from audited baseline')
    tree = ET.parse(ROOT / 'research/evidence/legacy-tests-verified.trx')
    counters = tree.find('.//{http://microsoft.com/schemas/VisualStudio/TeamTest/2010}Counters').attrib
    require(counters.get('passed') == str(baseline['passedTests']) and counters.get('failed') == '0'
            and counters.get('total') == str(baseline['passedTests']), 'Legacy test evidence is not 3 passed / 0 failed')
    after = snapshot()
    require(before == after, 'LEGACY_WORKSPACE_CHANGED_DURING_VALIDATION')
    checks.update(legacy_source_files_checked=len(files), legacy_head=before['head'],
                  legacy_branch_matches=before['branch']==baseline['branch'], legacy_clean=before['status']=='',
                  legacy_workspace_unchanged_during_validation=before==after, legacy_tests=counters,
                  legacy_tests_provenance='HISTORICAL_VERIFIED_TRX_NOT_RERUN',
                  legacy_vulnerability_audit='NOT_VERIFIED: historical NU1900 / TLS failure')

def run_check(name, fn):
    try:
        fn()
    except (OSError, ValueError, KeyError, TypeError, AttributeError, ET.ParseError) as exc:
        errors.append(f'{name}: malformed or missing input ({type(exc).__name__})')

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--mode', choices=['artifact-only','workspace-full'], default='artifact-only')
    parser.add_argument('--legacy-root', help='Audited legacy root; alternatively AMBIENT_TRANSLATE_LEGACY_ROOT')
    parser.add_argument('--output', type=Path, help='New evidence file, exclusive create; relative to working directory')
    args = parser.parse_args()
    provided = args.legacy_root or os.environ.get('AMBIENT_TRANSLATE_LEGACY_ROOT')
    legacy = Path(provided).expanduser().resolve() if provided else None
    now = datetime.now(timezone.utc)
    stamp = now.strftime('%Y%m%dT%H%M%S%fZ') + '-' + uuid.uuid4().hex[:8]
    tag = 'artifact' if args.mode == 'artifact-only' else 'workspace'
    output = (args.output or ROOT / 'research/evidence' / f'planning-validation-{tag}-{stamp}.json').resolve()
    for name, fn in [('artifacts',validate_artifacts),('metadata',validate_metadata),('dependencies',validate_dependencies)]:
        run_check(name,fn)
    blocked = args.mode == 'workspace-full' and legacy is None
    if args.mode == 'workspace-full' and legacy is not None:
        run_check('workspace-full',lambda:validate_workspace(legacy))
    if args.mode == 'artifact-only':
        checks['legacy_workspace'] = 'NOT_REQUESTED: artifact-only never inspects legacy source'
    revision = git(ROOT,'rev-parse','HEAD')
    checks['new_workspace_git'] = 'AVAILABLE' if revision else 'NOT_A_GIT_REPOSITORY_OR_GIT_UNAVAILABLE'
    checks['product_tests'] = 'NOT_RUN: planning only, no product implementation'
    status = 'FAIL' if errors else 'BLOCKED_EXTERNAL_LEGACY_ROOT' if blocked else 'PASS'
    result = {'status':status, 'mode':args.mode, 'workingDirectory':str(Path.cwd().resolve()),
              'legacyRoot':{'provided':bool(provided), 'source':'argument' if args.legacy_root else 'environment' if provided else None,
                            'locatorSha256':hashlib.sha256(str(legacy).encode('utf-8')).hexdigest() if legacy else None},
              'timestamp':now.isoformat(), 'validatorVersion':VERSION, 'validatorSha256':digest(Path(__file__)),
              'gitRevision':revision, 'checks':checks, 'errors':errors,
              'externalBlockers':['BLOCKED_EXTERNAL_LEGACY_ROOT'] if blocked else [], 'output':str(output)}
    try:
        output.parent.mkdir(parents=True, exist_ok=True)
        with output.open('x', encoding='utf-8') as stream:
            stream.write(json.dumps(result, ensure_ascii=False, indent=2)+'\n')
    except FileExistsError:
        result['status'] = 'FAIL'
        result['errors'].append('EVIDENCE_OUTPUT_EXISTS: refusing to overwrite existing file')
    except OSError:
        result['status'] = 'FAIL'
        result['errors'].append('EVIDENCE_OUTPUT_UNWRITABLE: no report stored')
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0 if result['status']=='PASS' else 2 if result['status']=='BLOCKED_EXTERNAL_LEGACY_ROOT' else 1

if __name__ == '__main__':
    sys.exit(main())
