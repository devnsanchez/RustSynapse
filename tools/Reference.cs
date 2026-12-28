// Test adapter only. The comparison script compiles this file with the pinned
// OpenSynapse methods. No Windows service, HID handle or native call is involved.
namespace OpenSynapse.Windows.Protocols;

enum DeviceCategory { Mouse }
enum RazerWaveDirectionAxis { Unknown, LeftRight, UpDown }
record Step(byte TransactionId, byte FixedArgument0);

// Supply the environment normally chosen by discovery, including a transaction
// ID supplied by the test. Fail on branches outside the selected protocol.
record RazerHidDeviceDefinition(byte TransactionId, ushort ProductId)
{
    public int? MaximumDpi => 20_000;
    public DeviceCategory Category => DeviceCategory.Mouse;
    public IReadOnlyList<int> PollingRates => [125, 500, 1000];
    public IReadOnlyDictionary<string, byte> Transactions { get; } = new Dictionary<string, byte>();
    public IReadOnlyDictionary<string, Step[]> CommandSequences { get; } = new Dictionary<string, Step[]>();
    public byte GetRequiredTransaction(string name) => TransactionId;
    public byte? GetFixedArgumentOrNull(string name, int index) => throw new NotSupportedException();
    public byte GetCommandSize(string name, byte fallback) => throw new NotSupportedException();
    public RazerWaveDirectionAxis WaveAxis => ProductId switch
    {
        0x0292 => RazerWaveDirectionAxis.LeftRight,
        0x0290 => RazerWaveDirectionAxis.Unknown,
        _ => throw new NotSupportedException()
    };
}

internal static partial class RazerHidMouseProtocol
{
    private static bool UsesSizedMatrixPackets(ushort pid) => throw new NotSupportedException();

    private static byte[] Evaluate(string[] args)
    {
        if (args[0] == "map")
        {
            var slot = byte.Parse(args[1]);
            var key = args[2] == "keyboard";
            var id = byte.Parse(args[3]);
            var mode = byte.Parse(args[4]);
            if (args[5] == "read")
            {
                return (key
                    ? RazerHidMappingProtocol.GetKeyAssignment(slot, id, mode)
                    : RazerHidMappingProtocol.GetAssignment(slot, id, mode)).Report;
            }
            // Independent function + data bytes from the reference action tables.
            var fixture = Convert.FromHexString(args[6]);
            return (key
                ? RazerHidMappingProtocol.SetKeyAssignment(slot, id, mode, fixture[0], fixture.AsSpan(1))
                : RazerHidMappingProtocol.SetAssignment(slot, id, mode, fixture[0], fixture.AsSpan(1))).Report;
        }
        if (args[0] == "report")
        {
            var raw = Convert.FromHexString(args[1]);
            return RazerFeatureReport.CreateRequest(raw[0], raw[1], raw[2], raw[3], raw.AsSpan(4));
        }
        if (args[0] == "battery")
        {
            var result = new byte[256];
            for (int level = 0; level < result.Length; level++)
            {
                var response = RazerFeatureReport.CreateRequest(0x3F, 2, 7, 0x80, [0, (byte)level]);
                response[1] = 2;
                result[level] = checked((byte)ParseBatteryPercent(response));
            }
            return result;
        }

        var tx = byte.Parse(args[1]);
        var mouse = new RazerHidDeviceDefinition(tx, 0x007D);
        switch (args[0])
        {
            case "dpi":
                var dpi = int.Parse(args[2]);
                return SetDpi(mouse, dpi, dpi, storage: 0).Report;
            case "poll":
                return SetPollingRate(mouse, int.Parse(args[2]), useHighRate: false).Single().Report;
            case "effect":
                bool keyboard = args[2] != "mouse";
                var model = args[2] switch
                {
                    "keyboard" => new RazerHidDeviceDefinition(tx, 0x0292),
                    "wireless" => new RazerHidDeviceDefinition(tx, 0x0290),
                    _ => mouse
                };
                var rgb2 = args.Length > 7 ? Convert.FromHexString(args[7]) : new byte[3];
                var rgb = Convert.FromHexString(args[4]);
                var settings = new RazerHidLightingSettings(
                    Enum.Parse<RazerHidLightingEffect>(args[3]),
                    Speed: args.Length > 5 ? byte.Parse(args[5]) : (byte)2,
                    Direction: args.Length > 6 ? byte.Parse(args[6]) : (byte)1,
                    Primary: new RazerHidColor(rgb[0], rgb[1], rgb[2]),
                    Secondary: new RazerHidColor(rgb2[0], rgb2[1], rgb2[2]));
                return CreateExtended(model, "fixture", settings,
                    RazerHidStorage.Persistent,
                    keyboard ? RazerHidLedZone.Backlight : RazerHidLedZone.Logo).Report;
            default:
                throw new ArgumentException("Unknown test operation.");
        }
    }

    static void Main(string[] args)
    {
        Console.Out.NewLine = "\n";
        try
        {
            Console.WriteLine(Convert.ToHexString(Evaluate(args)));
        }
        catch (ArgumentOutOfRangeException)
        {
            Console.WriteLine("REJECT");
        }
    }
}
