-- 0008 hat `degree` mit 0 angelegt. Graphen, die vorher importiert wurden, hätten bis zum
-- nächsten Re-Import keinen Grad und würden in der Symbolsuche nur alphabetisch sortiert.
-- Gleiche Zählung wie beim Import: ohne Schleifen, nur Kanten zwischen vorhandenen Knoten.

UPDATE code_node SET degree =
    (SELECT COUNT(*) FROM code_edge e
      WHERE e.graph_id = code_node.graph_id
        AND e.src_key = code_node.key
        AND e.dst_key <> e.src_key
        AND EXISTS (SELECT 1 FROM code_node o WHERE o.graph_id = e.graph_id AND o.key = e.dst_key))
  + (SELECT COUNT(*) FROM code_edge e
      WHERE e.graph_id = code_node.graph_id
        AND e.dst_key = code_node.key
        AND e.dst_key <> e.src_key
        AND EXISTS (SELECT 1 FROM code_node o WHERE o.graph_id = e.graph_id AND o.key = e.src_key));
