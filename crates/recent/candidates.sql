-- Files that changed or arrived between ?1 and ?2 (nanoseconds since 1970), newest first, at most ?3.
SELECT f.id, d.root_id, r.path, d.rel_path, f.name, f.modified_ns, f.created_ns
FROM files f
JOIN directories d ON d.id = f.dir_id
JOIN scan_roots r ON r.id = d.root_id
WHERE f.missing_ns IS NULL
  AND max(ifnull(f.modified_ns, 0), ifnull(f.created_ns, 0)) BETWEEN ?1 AND ?2
ORDER BY max(ifnull(f.modified_ns, 0), ifnull(f.created_ns, 0)) DESC
LIMIT ?3
