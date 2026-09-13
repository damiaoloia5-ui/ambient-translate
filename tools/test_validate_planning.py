"""Behavior regressions against copied planning packages, never edit the legacy repo."""
from pathlib import Path
from datetime import datetime, timezone
import argparse
import hashlib
import json
import os
import runpy
import shutil
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class ValidatorCases(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        work = ROOT / 'research/work'
        work.mkdir(parents=True, exist_ok=True)
        cls.workspace = Path(tempfile.mkdtemp(prefix='planning-1.1.1-regression-', dir=work))
        cls.base = cls.workspace / 'portable baseline 无旧源码'
        cls.base.mkdir()
        for name in ['docs','tests/golden','tools']:
            shutil.copytree(ROOT/name, cls.base/name, ignore=shutil.ignore_patterns('__pycache__'))
        for name in ['README.md','LICENSE_MATRIX.md','research/README.md']:
            (cls.base/name).parent.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(ROOT/name,cls.base/name)
        catalog = json.loads((ROOT/'research/evidence/evidence-catalog-planning-1.0.json').read_text(encoding='utf-8'))
        entries = [e['path'] for e in catalog['files']] + [
            'research/evidence/evidence-catalog-planning-1.0.json','research/evidence/planning-1.1-user-request.md']
        # Copy the evidence package too: current review documents may link reports.
        for name in [p.relative_to(ROOT).as_posix() for p in (ROOT/'research/evidence').iterdir() if p.is_file()]:
            (cls.base/name).parent.mkdir(parents=True,exist_ok=True)
            shutil.copyfile(ROOT/name,cls.base/name)
        cls.original_hashes = {n:digest(ROOT/n) for n in entries}
        cls.invocations = []
        cls.dependency_scenarios = {}

    @classmethod
    def tearDownClass(cls):
        for name, sha in cls.original_hashes.items():
            if digest(ROOT/name) != sha:
                raise AssertionError('Original evidence modified during regression suite')
        # Retain isolated fixtures under ignored research/work for inspection.

    def setUp(self):
        self.package = self.workspace / self._testMethodName
        shutil.copytree(self.base, self.package)

    def run_validator(self, *args, env_root=None):
        env = dict(os.environ, PYTHONIOENCODING='utf-8')
        env.pop('AMBIENT_TRANSLATE_LEGACY_ROOT', None)
        if env_root is not None:
            env['AMBIENT_TRANSLATE_LEGACY_ROOT'] = str(env_root)
        proc = subprocess.run([sys.executable,str(self.package/'tools/validate_planning.py'),*map(str,args)],
                              cwd=self.workspace, env=env, capture_output=True, encoding='utf-8', timeout=60)
        try:
            result = json.loads(proc.stdout)
        except ValueError:
            self.fail(f'Validator did not return structured JSON, exit={proc.returncode}: {proc.stderr}')
        self.invocations.append({'test':self._testMethodName,'exitCode':proc.returncode,'status':result['status'],
                                 'errors':result['errors'],'evidenceSha256':digest(Path(result['output'])) if Path(result['output']).is_file() else None})
        self.assertIn(proc.returncode,[0,1,2])
        for key in ['mode','workingDirectory','legacyRoot','timestamp','validatorVersion','gitRevision','validatorSha256']:
            self.assertIn(key,result)
        self.assertEqual(result['workingDirectory'],str(self.workspace.resolve()))
        if result['legacyRoot']['provided']:
            self.assertRegex(result['legacyRoot']['locatorSha256'],r'^[a-f0-9]{64}$')
            self.assertNotIn(str(self.legacy_root),json.dumps(result,ensure_ascii=False))
        return proc.returncode,result

    def mutate(self, name, old, new):
        path=self.package/name
        text=path.read_text(encoding='utf-8-sig')
        self.assertIn(old,text)
        path.write_text(text.replace(old,new,1),encoding='utf-8')

    def assert_failure(self, fragment):
        code,result=self.run_validator('--mode','artifact-only')
        self.assertEqual((code,result['status']),(1,'FAIL'))
        self.assertTrue(any(fragment in e for e in result['errors']),result['errors'])

    def test_01_portable_artifact_without_legacy(self):
        self.assertFalse((self.package/'research/legacy-validation').exists())
        code,r=self.run_validator()  # default mode, cwd is outside package
        self.assertEqual((code,r['status']),(0,'PASS'),r['errors'])
        self.assertEqual(r['mode'],'artifact-only')
        self.assertFalse(r['legacyRoot']['provided'])
        self.assertTrue(Path(r['output']).name.startswith('planning-validation-artifact-'))

    def test_02_correct_legacy(self):
        code,r=self.run_validator('--mode','workspace-full','--legacy-root',self.legacy_root)
        self.assertEqual((code,r['status']),(0,'PASS'),r['errors'])
        self.assertEqual(r['checks']['legacy_source_files_checked'],31)
        self.assertTrue(r['checks']['legacy_workspace_unchanged_during_validation'])
        self.assertEqual(r['checks']['legacy_tests']['passed'],'3')

    def test_03_wrong_legacy_root(self):
        old=self.package/'research/evidence/planning-validation.json'
        sha=digest(old)
        for root in [self.workspace/'absent legacy secret locator',self.package]:
            code,r=self.run_validator('--mode','workspace-full','--legacy-root',root)
            self.assertEqual((code,r['status']),(1,'FAIL'))
            self.assertEqual(len(r['errors']),1,r['errors'])
            self.assertTrue(r['errors'][0].startswith('LEGACY_ROOT_INVALID'))
            self.assertNotIn(str(root),json.dumps(r,ensure_ascii=False))
            self.assertEqual(digest(old),sha)

    def test_04_repeated_runs_preserve_evidence(self):
        code,first=self.run_validator('--mode','artifact-only')
        self.assertEqual(code,0,first['errors'])
        path=Path(first['output']); sha=digest(path)
        code,second=self.run_validator('--mode','artifact-only')
        self.assertEqual(code,0,second['errors'])
        self.assertNotEqual(first['output'],second['output'])
        self.assertTrue(path.is_file())
        self.assertEqual(digest(path),sha)

    def test_05_broken_markdown(self):
        self.mutate('README.md','## 规划索引','[broken](missing-document.md)\n\n## 规划索引')
        self.assert_failure('Broken link')

    def test_06_broken_adr(self):
        self.mutate('docs/adr/ADR-001-monorepo.md','## Decision','## RemovedDecision')
        self.assert_failure('ADR-001-monorepo.md missing Decision')

    def test_07_broken_phase(self):
        self.mutate('docs/ZCODE_EXECUTION_PLAN.md','## Phase 8 —','## Phase 18 —')
        self.assert_failure('Phase 0 through 13')

    def test_08_broken_requirements(self):
        self.mutate('docs/requirements-traceability.md','| 54 |','| 154 |')
        self.assert_failure('Request sections 0..69')

    def test_09_broken_utf8_span(self):
        path=self.package/'tests/golden/segments.seed.jsonl'
        rows=[json.loads(s) for s in path.read_text(encoding='utf-8').splitlines() if s.strip()]
        next(r for r in rows if r['expectedProtectedSpans'])['expectedProtectedSpans'][0]['original']='WRONG'
        path.write_text('\n'.join(json.dumps(r,ensure_ascii=False) for r in rows)+'\n',encoding='utf-8')
        self.assert_failure('Span byte mismatch')

    def test_10_missing_legacy_root_is_external_blocker(self):
        code,r=self.run_validator('--mode','workspace-full')
        self.assertEqual((code,r['status']),(2,'BLOCKED_EXTERNAL_LEGACY_ROOT'))
        self.assertEqual(r['errors'],[])
        self.assertEqual(r['externalBlockers'],['BLOCKED_EXTERNAL_LEGACY_ROOT'])

    def test_11_environment_and_argument_precedence(self):
        code,r=self.run_validator('--mode','workspace-full',env_root=self.legacy_root)
        self.assertEqual((code,r['status']),(0,'PASS'),r['errors'])
        self.assertEqual(r['legacyRoot']['source'],'environment')
        code,r=self.run_validator('--mode','workspace-full','--legacy-root',self.legacy_root,env_root=self.workspace/'wrong')
        self.assertEqual((code,r['status']),(0,'PASS'),r['errors'])
        self.assertEqual(r['legacyRoot']['source'],'argument')

    def test_12_output_is_exclusive(self):
        target=self.package/'custom evidence/report.json'
        code,r=self.run_validator('--output',target)
        self.assertEqual(code,0,r['errors']); sha=digest(target)
        code,r=self.run_validator('--output',target)
        self.assertEqual((code,r['status']),(1,'FAIL'))
        self.assertTrue(any(e.startswith('EVIDENCE_OUTPUT_EXISTS') for e in r['errors']))
        self.assertEqual(digest(target),sha)

    def test_13_explicit_historical_output_is_refused(self):
        old=self.package/'research/evidence/planning-validation.json'; sha=digest(old)
        code,r=self.run_validator('--output',old)
        self.assertEqual((code,r['status']),(1,'FAIL'))
        self.assertEqual(digest(old),sha)
        self.assertTrue(any(e.startswith('EVIDENCE_OUTPUT_EXISTS') for e in r['errors']))

    def test_14_corrupted_historical_evidence(self):
        path=self.package/'research/evidence/legacy-test-verified.txt'
        path.write_bytes(path.read_bytes()+b'\ncorrupted\n')
        self.assert_failure('Historical evidence hash mismatch')

    def test_15_unrelated_platform_dependency(self):
        path=self.package/'docs/execution-dependencies.json'
        dag=json.loads(path.read_text(encoding='utf-8'))
        dag['engineering']['P11'].append('P10')
        path.write_text(json.dumps(dag),encoding='utf-8')
        self.assert_failure('Unrelated platform blocker reaches iOS')

    def test_16_license_metadata(self):
        self.mutate('docs/13-license-matrix.md','| Commercial use |','| Removed |')
        self.assert_failure('License metadata columns incomplete')

    def test_17_research_metadata(self):
        self.mutate('docs/research-sources.md','| R01 |','| R99 |')
        self.assert_failure('Research source metadata')

    def test_18_subtitle_stale_guard(self):
        self.mutate('tests/golden/subtitle-sequences.json','"resurrectExpiredSubtitle": false','"resurrectExpiredSubtitle": true')
        self.assert_failure('Subtitle guard changed')

    def test_19_artifact_ignores_wrong_legacy_root(self):
        code,r=self.run_validator('--mode','artifact-only','--legacy-root',self.workspace/'absent')
        self.assertEqual((code,r['status']),(0,'PASS'),r['errors'])
        self.assertNotIn('legacy_source_files_checked',r['checks'])

    def test_20_revision_mapping(self):
        self.mutate('docs/requirements-traceability.md','| A |','| X |')
        self.assert_failure('Revision mapping')

    def dependency_fixture(self):
        dag=json.loads((self.package/'docs/execution-dependencies.json').read_text(encoding='utf-8'))
        evaluate=runpy.run_path(str(self.package/'tools/validate_planning.py'))['engineering_readiness']
        states={n:'PASS' for n in dag['engineering']}
        states.update({n:'PASS' for items in dag.get('entryPrerequisites',{}).values() for n in items})
        return dag,evaluate,states

    def test_21_case_A_web_failure_does_not_block_foundation(self):
        dag,evaluate,states=self.dependency_fixture()
        states.update({'P3':'FAIL','P3-DOM':'PASS'})
        states.pop('P4')
        result=evaluate(dag,'P4',states)
        self.assertEqual(result,{'status':'READY','blockers':{}})
        self.dependency_scenarios['A']={'P3':'FAIL','P3-DOM':'PASS','P4':result['status']}
        # The superseded dependency must reproduce the blocked behavior.
        dag['engineering']['P4']=['P2','P3']
        self.assertEqual(evaluate(dag,'P4',states)['status'],'NOT_READY')

    def test_22_case_B_ocr_failure_does_not_block_subtitles(self):
        dag,evaluate,states=self.dependency_fixture()
        states.update({'P5':'FAIL','P5-OCR':'FAIL'})
        states.pop('P6')
        result=evaluate(dag,'P6',states)
        self.assertEqual(result,{'status':'READY','blockers':{}})
        self.dependency_scenarios['B']={'P5-OCR':'FAIL','P6':result['status']}
        dag['engineering']['P6']=['P5']
        self.assertEqual(evaluate(dag,'P6',states)['status'],'NOT_READY')

    def test_23_case_C_asr_failure_does_not_block_screen(self):
        dag,evaluate,states=self.dependency_fixture()
        states.update({'P6':'FAIL','P6-ASR-VAD-RUNTIME-MODEL-LICENSE':'FAIL'})
        states.pop('P5')
        result=evaluate(dag,'P5',states)
        self.assertEqual(result,{'status':'READY','blockers':{}})
        self.dependency_scenarios['C']={'P6-ASR':'FAIL','P5':result['status']}

    def test_24_case_D_human_review_does_not_block_mobile(self):
        dag,evaluate,states=self.dependency_fixture()
        states.update({'P7D':'BLOCKED_EXTERNAL','P7D-Windows':'BLOCKED_EXTERNAL'})
        states.pop('P8');states.pop('P11')
        outcomes={node:evaluate(dag,node,states)['status'] for node in ['P8','P11']}
        self.assertEqual(outcomes,{'P8':'READY','P11':'READY'})
        self.dependency_scenarios['D']={'P7D':'BLOCKED_EXTERNAL',**outcomes}

    def test_25_case_E_android_device_does_not_block_ios(self):
        dag,evaluate,states=self.dependency_fixture()
        states.update({'Android-Device':'BLOCKED_EXTERNAL','P8':'BLOCKED_EXTERNAL','P9':'BLOCKED_EXTERNAL','P10':'BLOCKED_EXTERNAL'})
        states.pop('P11')
        result=evaluate(dag,'P11',states)
        self.assertEqual(result,{'status':'READY','blockers':{}})
        self.dependency_scenarios['E']={'Android-Device':'BLOCKED_EXTERNAL','P11':result['status']}

    def test_26_subtitle_own_prerequisites_still_required(self):
        dag,evaluate,states=self.dependency_fixture()
        for required in ['P4','P2','P6-ASR-VAD-RUNTIME-MODEL-LICENSE','P6-AUDIO-CORPUS']:
            with self.subTest(required=required):
                result=evaluate(dag,'P6',{**states,required:'NOT_RUN'})
                self.assertEqual(result['status'],'NOT_READY')
                self.assertIn(required,result['blockers'])

    def test_27_windows_release_still_requires_both_capabilities(self):
        dag,evaluate,states=self.dependency_fixture()
        gate=dag['release']['P12-Windows']
        self.assertIn('P5',gate['engineeringPrerequisites'])
        self.assertIn('P6',gate['engineeringPrerequisites'])
        self.assertEqual(gate['qualityGate'],'P7D-Windows')
        for failed in ['P5','P6']:
            with self.subTest(failed=failed):
                current={**states,failed:'FAIL'}
                satisfied=all(current.get(n)=='PASS' and evaluate(dag,n,current)['status']=='READY' for n in gate['engineeringPrerequisites'])
                self.assertFalse(satisfied,'Independent engineering must not bypass Windows release gates')


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--legacy-root',default=os.environ.get('AMBIENT_TRANSLATE_LEGACY_ROOT'))
    parser.add_argument('--output',type=Path)
    args=parser.parse_args()
    if not args.legacy_root:
        parser.error('BLOCKED_EXTERNAL_LEGACY_ROOT: full regression includes a real legacy verification')
    ValidatorCases.legacy_root=Path(args.legacy_root).resolve()
    now=datetime.now(timezone.utc)
    output=args.output or ROOT/'research/evidence'/f'planning-validator-regression-{now.strftime("%Y%m%dT%H%M%S%fZ")}.json'
    # Reserve output before running tests, never overwrite an old result.
    output.parent.mkdir(parents=True,exist_ok=True)
    with output.open('x',encoding='utf-8') as stream:
        result=unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(ValidatorCases))
        report={'status':'PASS' if result.wasSuccessful() else 'FAIL','timestamp':now.isoformat(),
                'validatorVersion':'1.1.1','validatorSha256':digest(ROOT/'tools/validate_planning.py'),
                'testRunnerSha256':digest(Path(__file__)),'testsRun':result.testsRun,
                'failures':[str(t) for t,_ in result.failures],'errors':[str(t) for t,_ in result.errors],
                'skipped':len(result.skipped),'historicalEvidenceUnchanged':all(digest(ROOT/n)==h for n,h in ValidatorCases.original_hashes.items()),
                'fixtureDirectoryName':ValidatorCases.workspace.name,'invocations':ValidatorCases.invocations,
                'dependencyScenarios':ValidatorCases.dependency_scenarios}
        stream.write(json.dumps(report,ensure_ascii=False,indent=2)+'\n')
    print(json.dumps({'status':report['status'],'testsRun':result.testsRun,'output':str(output)},ensure_ascii=False))
    return 0 if result.wasSuccessful() else 1


if __name__=='__main__':
    sys.exit(main())
