"""Exercise the offline validator with generated schemas, never third-party controls."""

from hashlib import sha256
from pathlib import Path
from subprocess import run
import sys
from tempfile import TemporaryDirectory
from zipfile import ZipFile


ROOT = Path(__file__).resolve().parents[2]
TOOL = ROOT / 'tools/scorm_acceptance/validate-controls.ps1'
CP = 'http://www.imsproject.org/xsd/imscp_rootv1p1p2'
ADL = 'http://www.adlnet.org/xsd/adlcp_rootv1p2'
XML = 'http://www.w3.org/XML/1998/namespace'
CP_NAME = 'imscp_rootv1p1p2.xsd'
ADL_NAME = 'adlcp_rootv1p2.xsd'
XML_NAME = 'ims_xml.xsd'
SCHEMAS = {
    XML_NAME: f'''<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema" targetNamespace="{XML}">
      <xs:attribute name="lang" type="xs:language"/>
    </xs:schema>''',
    CP_NAME: f'''<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:cp="{CP}"
      elementFormDefault="qualified" targetNamespace="{CP}">
      <xs:import namespace="{XML}" schemaLocation="{XML_NAME}"/>
      <xs:complexType name="Resource"/>
      <xs:element name="manifest"><xs:complexType><xs:sequence>
      <xs:element name="resource" type="cp:Resource"/>
      </xs:sequence><xs:attribute ref="xml:lang" use="required"/></xs:complexType></xs:element>
    </xs:schema>''',
    ADL_NAME: f'''<xs:schema xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:cp="{CP}" targetNamespace="{ADL}">
      <xs:import namespace="{CP}" schemaLocation="{CP_NAME}"/>
      <xs:complexType name="Sco"><xs:complexContent><xs:extension base="cp:Resource">
      <xs:attribute name="kind" type="xs:string" use="required"/>
      </xs:extension></xs:complexContent></xs:complexType>
    </xs:schema>''',
}
MANIFEST = f'''<manifest xmlns="{CP}" xmlns:adl="{ADL}" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"
  xsi:schemaLocation="{CP} {CP_NAME} {ADL} {ADL_NAME}" xml:lang="en">
  <resource xsi:type="adl:Sco" kind="sco"/>
</manifest>'''


def test_case(parent, shell, name, expected, manifest=MANIFEST, schemas=SCHEMAS,
              extra=None, approval=None):
    archive = parent / f'{name}.zip'
    with ZipFile(archive, 'x') as package:
        package.writestr('imsmanifest.xml', manifest)
        for filename, text in schemas.items():
            package.writestr(filename, text)
        if extra:
            package.writestr(extra, 'duplicate')
    original = sha256(archive.read_bytes()).digest()
    if approval is None:
        approval = SCHEMAS | schemas
    inputs = [sha256(approval[filename].encode()).hexdigest() for filename in (CP_NAME, ADL_NAME, XML_NAME)]
    result = run([shell, '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', str(TOOL),
                  '-ArchivePath', str(archive), '-CpSha256', inputs[0], '-AdlSha256', inputs[1],
                  '-XmlSha256', inputs[2]], capture_output=True, timeout=25)
    assert sha256(archive.read_bytes()).digest() == original, name
    log = (result.stdout + result.stderr).decode(errors='replace')
    assert expected in log, (name, log)
    assert (result.returncode == 0) == (name == 'valid'), (name, log)
    print(f'PASS: {name}')


def main(shell):
    with TemporaryDirectory(prefix='generated-scorm-controls-', dir=ROOT / 'target') as directory:
        parent = Path(directory)
        test_case(parent, shell, 'valid', 'manifest validates')
        test_case(parent, shell, 'missing-schema', 'Expected one root package member',
                  schemas={CP_NAME: SCHEMAS[CP_NAME], ADL_NAME: SCHEMAS[ADL_NAME]})
        test_case(parent, shell, 'wrong-digest', 'Unapproved control-file bytes',
                  schemas=SCHEMAS | {CP_NAME: SCHEMAS[CP_NAME] + '\n'}, approval=SCHEMAS)
        test_case(parent, shell, 'external-import', 'Unexpected control dependency',
                  schemas=SCHEMAS | {CP_NAME: SCHEMAS[CP_NAME].replace(XML_NAME, 'file:///private.xsd')})
        test_case(parent, shell, 'missing-import', 'Unexpected control dependency count',
                  schemas=SCHEMAS | {CP_NAME: SCHEMAS[CP_NAME].replace(
                      f'<xs:import namespace="{XML}" schemaLocation="{XML_NAME}"/>', '')})
        test_case(parent, shell, 'unclear-local-reference', 'approved root control files',
                  manifest=MANIFEST.replace(CP_NAME, '../' + CP_NAME))
        test_case(parent, shell, 'case-collision', 'Expected one root package member', extra=XML_NAME.upper())
        test_case(parent, shell, 'invalid-manifest', 'Manifest schema validation failed',
                  manifest=MANIFEST.replace(' kind="sco"', ''))
        test_case(parent, shell, 'manifest-dtd', 'DTD', manifest='<!DOCTYPE manifest>' + MANIFEST)


if __name__ == '__main__':
    main(sys.argv[1])
