using System.Reflection;

// Temporary probe: lists the sherpa-onnx managed API surface so the
// smoke test uses real names, not guesses. Deleted after P0B locks.
var asm = Assembly.LoadFrom(
    @"C:/Users/Lenovo/Documents/Codex/.cache/dotnet/.nuget/packages/org.k2fsa.sherpa.onnx/1.13.8/lib/net6.0/sherpa-onnx.dll");
foreach (var t in asm.GetExportedTypes().Where(t => t.Name.Contains("Online")).OrderBy(t => t.Name))
{
    Console.WriteLine($"== {t.FullName}");
    foreach (var m in t.GetMembers(BindingFlags.Public | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly).Take(14))
    {
        Console.WriteLine($"   {m.MemberType}: {m}");
    }
}
