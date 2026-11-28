// hwdash-sensors — lee sensores con LibreHardwareMonitorLib.
//
// Protocolo con hwdash-agent (stdin/stdout, una línea por mensaje):
//   agente  -> "\n"                       (pide una lectura)
//   helper  -> {"Text":"root","Children":[...]}\n
// El JSON imita la forma de /data.json de LHM (HardwareId, SensorId, Type,
// RawValue), así el agente reutiliza el mismo intérprete.
// Diagnóstico por stderr. Termina cuando se cierra stdin.
//
// Uso manual:  hwdash-sensors.exe --once   (imprime una lectura y sale)

using System.Text;
using System.Text.Json;
using LibreHardwareMonitor.Hardware;

var protocolOut = new StreamWriter(Console.OpenStandardOutput(), new UTF8Encoding(false)) { AutoFlush = true };
// Cualquier Console.Write de la librería va a stderr y no rompe el protocolo.
Console.SetOut(Console.Error);

bool once = args.Contains("--once");

var computer = new Computer
{
    IsCpuEnabled = true,
    IsGpuEnabled = true,
    // Placa base, RAM, discos, red, etc. no se usan: abrirlos cuesta tiempo
    // y accesos a SMBus/SuperIO innecesarios.
};

try
{
    computer.Open();
}
catch (Exception e)
{
    Console.Error.WriteLine($"error al abrir sensores: {e.Message}");
}

foreach (var hw in computer.Hardware)
{
    Console.Error.WriteLine($"hardware: {hw.HardwareType} {hw.Identifier} \"{hw.Name}\"");
}

try
{
    if (once)
    {
        Update(computer);
        Thread.Sleep(500);
        protocolOut.WriteLine(Snapshot(computer, indented: true));
        return;
    }

    while (Console.In.ReadLine() is not null)
    {
        Update(computer);
        protocolOut.WriteLine(Snapshot(computer, indented: false));
    }
}
finally
{
    computer.Close();
}

static void Update(Computer computer)
{
    foreach (var hw in computer.Hardware)
    {
        try
        {
            hw.Update();
            foreach (var sub in hw.SubHardware) sub.Update();
        }
        catch (Exception e)
        {
            Console.Error.WriteLine($"error al actualizar {hw.Identifier}: {e.Message}");
        }
    }
}

static string Snapshot(Computer computer, bool indented)
{
    using var ms = new MemoryStream();
    using (var w = new Utf8JsonWriter(ms, new JsonWriterOptions { Indented = indented }))
    {
        w.WriteStartObject();
        w.WriteString("Text", "root");
        w.WriteString("Version", typeof(Computer).Assembly.GetName().Version?.ToString());
        w.WriteStartArray("Children");
        foreach (var hw in computer.Hardware) WriteHardware(w, hw);
        w.WriteEndArray();
        w.WriteEndObject();
    }
    return Encoding.UTF8.GetString(ms.ToArray());
}

static void WriteHardware(Utf8JsonWriter w, IHardware hw)
{
    w.WriteStartObject();
    w.WriteString("Text", hw.Name);
    w.WriteString("HardwareId", hw.Identifier.ToString());
    w.WriteStartArray("Children");
    foreach (var s in hw.Sensors)
    {
        w.WriteStartObject();
        w.WriteString("Text", s.Name);
        w.WriteString("SensorId", s.Identifier.ToString());
        w.WriteString("Type", s.SensorType.ToString());
        if (s.Value is float v && float.IsFinite(v)) w.WriteNumber("RawValue", v);
        else w.WriteNull("RawValue");
        w.WriteEndObject();
    }
    foreach (var sub in hw.SubHardware) WriteHardware(w, sub);
    w.WriteEndArray();
    w.WriteEndObject();
}
