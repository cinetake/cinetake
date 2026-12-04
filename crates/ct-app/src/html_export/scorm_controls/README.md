# SCORM 1.2 control files

This folder is empty on purpose. The SCORM 1.2 Preview package does not carry
XML control files until the owner approves a redistributable set.

Cinetake 0.1.0-beta.2 shipped the IMS/ADL bundle files unchecked. They were
withdrawn in beta.3: the bundle's `ims_xml.xsd` declares the XML namespace as
its default namespace, which Namespaces in XML forbids, so the offline
validator refuses it. A replacement XML-namespace schema (for example the W3C
`xml.xsd`) needs the owner's approval first.

## Prerequisites

- `imscp_rootv1p1p2.xsd` (IMS Content Packaging 1.1.2 root), target namespace
  `http://www.imsproject.org/xsd/imscp_rootv1p1p2`. It imports only the XML
  namespace from the local name `ims_xml.xsd`.
- `adlcp_rootv1p2.xsd` (ADL SCORM 1.2 extensions), target namespace
  `http://www.adlnet.org/xsd/adlcp_rootv1p2`. It imports only the CP namespace
  from the local name `imscp_rootv1p1p2.xsd`.
- `ims_xml.xsd`, a validator-compatible schema for the XML namespace
  `http://www.w3.org/XML/1998/namespace`, without imports.
- For each file: source, retrieval date, SHA-256, the licence or permission
  that allows redistribution in the package, and any notices the licence
  requires. Record these in `PROVENANCE.md` in this folder and in the release
  notices.

Do not obtain or alter these files as part of an implementation change.

## Installation

1. Copy the three unchanged files into this folder.
2. In `../scorm_controls.rs`, replace `INSTALLED` with the `Some(Approved { .. })`
   example from its documentation and fill in the three SHA-256 values.
3. Run the focused checks:

   ```text
   cargo test -p ct-app --lib -- html_export::tests::scorm scorm_grant mixed_scorm_html
   ```

   The inventory checks in these tests expect the three extra members as soon
   as `INSTALLED` is set.

   `scorm_schemas::installed_controls_validate_fresh_exports` then renders a
   quiz and a no-quiz package and validates both with
   `tools/scorm_acceptance/validate-controls.ps1` against the pinned digests.
4. Run `tools/scorm_acceptance/cli.py` with `--controls` on a fresh CLI export.

With the slot filled, every SCORM export adds the three files after
`imsmanifest.xml` and declares the two root schemas through
`xsi:schemaLocation`. Passing validation does not certify SCORM conformance or
LMS compatibility. Keep the export labelled Preview until the LMS acceptance in
`docs/windows-release-closeout.md` passes.
