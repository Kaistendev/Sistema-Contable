INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
CROSS JOIN permissions p
WHERE r.code IN ('organization_owner', 'company_admin')
  AND p.code IN (
      'company.commercial_documents.view',
      'company.commercial_documents.manage',
      'company.commercial_documents.approve',
      'company.tax_rules.view',
      'company.tax_rules.manage',
      'company.tax_rules.approve'
  )
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
CROSS JOIN permissions p
WHERE r.code = 'accountant'
  AND p.code IN (
      'company.commercial_documents.view',
      'company.commercial_documents.manage',
      'company.tax_rules.view',
      'company.tax_rules.manage'
  )
ON CONFLICT DO NOTHING;

INSERT INTO role_permissions (organization_id, role_id, permission_code)
SELECT r.organization_id, r.id, p.code
FROM roles r
CROSS JOIN permissions p
WHERE r.code IN ('assistant', 'auditor')
  AND p.code IN ('company.commercial_documents.view', 'company.tax_rules.view')
ON CONFLICT DO NOTHING;