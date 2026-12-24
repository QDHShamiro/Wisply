using UnityEditor;
using UnityEngine;
public static class UnityFbxProbe {
    public static void Run() {
        AssetDatabase.Refresh();
        foreach (var g in AssetDatabase.FindAssets("t:Model", new[] { "Assets/M" })) {
            var path = AssetDatabase.GUIDToAssetPath(g);
            var go = AssetDatabase.LoadAssetAtPath<GameObject>(path);
            var imp = (ModelImporter)AssetImporter.GetAtPath(path);
            var inst = Object.Instantiate(go);
            var b = new Bounds(); bool first = true;
            foreach (var r in inst.GetComponentsInChildren<Renderer>()) {
                if (first) { b = r.bounds; first = false; } else b.Encapsulate(r.bounds);
            }
            Debug.Log($"PROBE {path} size={b.size.x:F3}x{b.size.y:F3}x{b.size.z:F3} min_y={b.min.y:F3} fileScale={imp.fileScale} useFileScale={imp.useFileScale} renderers={inst.GetComponentsInChildren<Renderer>().Length}");
        }
    }
}
