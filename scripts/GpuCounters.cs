using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;

namespace DynamicBarGpu {
    public sealed class Sample {
        public string Name;
        public double Percent;
        public uint Status;
    }
    public sealed class CounterQuery : IDisposable {
        const uint MoreData = 0x800007D2, NoData = 0x800007D5, FormatDouble = 0x200;
        const uint MaxBuffer = 16 * 1024 * 1024;
        IntPtr query, counter;
        bool primed;
        [StructLayout(LayoutKind.Explicit, Size=16)]
        struct Value { [FieldOffset(0)] public uint Status; [FieldOffset(8)] public double Percent; }
        [StructLayout(LayoutKind.Sequential)]
        struct Item { public IntPtr Name; public Value Value; }
        [DllImport("pdh.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
        static extern uint PdhOpenQueryW(string source, UIntPtr user, out IntPtr query);
        [DllImport("pdh.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
        static extern uint PdhAddEnglishCounterW(IntPtr query, string path, UIntPtr user, out IntPtr counter);
        [DllImport("pdh.dll", ExactSpelling=true)]
        static extern uint PdhCollectQueryData(IntPtr query);
        [DllImport("pdh.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
        static extern uint PdhGetFormattedCounterArrayW(IntPtr counter, uint format, ref uint bytes, out uint count, IntPtr buffer);
        [DllImport("pdh.dll", ExactSpelling=true)]
        static extern uint PdhCloseQuery(IntPtr query);
        static void Check(uint code) {
            if (code != 0) throw new InvalidOperationException("GPU counter error 0x" + code.ToString("X8"));
        }
        public CounterQuery() {
            try {
                Check(PdhOpenQueryW(null, UIntPtr.Zero, out query));
                Check(PdhAddEnglishCounterW(query, @"\GPU Engine(*)\Utilization Percentage", UIntPtr.Zero, out counter));
            } catch { Dispose(); throw; }
        }
        public Sample[] Read() {
            if (query == IntPtr.Zero) throw new ObjectDisposedException("GPU query");
            uint collected = PdhCollectQueryData(query);
            if (collected == NoData) return new Sample[0];
            Check(collected);
            // Rate counters need two collections separated by the caller's sampling interval.
            if (!primed) { primed = true; return new Sample[0]; }
            for (int attempt=0; attempt<3; attempt++) {
                uint bytes=0, count;
                uint result=PdhGetFormattedCounterArrayW(counter,FormatDouble,ref bytes,out count,IntPtr.Zero);
                if (result == NoData || (result == 0 && bytes == 0)) return new Sample[0];
                if (result != MoreData) Check(result);
                if (bytes == 0 || bytes > MaxBuffer) throw new InvalidOperationException("Invalid GPU counter buffer size");
                uint allocated=bytes;
                IntPtr buffer=Marshal.AllocHGlobal((int)allocated);
                try {
                    result=PdhGetFormattedCounterArrayW(counter,FormatDouble,ref bytes,out count,buffer);
                    if (result == MoreData) continue;
                    if (result == NoData) return new Sample[0];
                    Check(result);
                    if (bytes > allocated) throw new InvalidOperationException("GPU counter buffer changed");
                    return Parse(buffer,bytes,count);
                } finally { Marshal.FreeHGlobal(buffer); }
            }
            throw new InvalidOperationException("GPU counters changed too often during collection");
        }
        // Public for synthetic-buffer tests; this method does not query Windows.
        public static Sample[] Parse(IntPtr buffer, uint bytes, uint count) {
            int stride=Marshal.SizeOf(typeof(Item));
            long items=(long)stride*count;
            if (buffer == IntPtr.Zero || bytes > MaxBuffer || items > bytes) throw new ArgumentException("Truncated GPU array");
            long start=buffer.ToInt64(), end=checked(start+bytes), names=checked(start+items);
            var output=new List<Sample>();
            for (uint index=0; index<count; index++) {
                var item=(Item)Marshal.PtrToStructure(new IntPtr(start+(long)index*stride),typeof(Item));
                long text=item.Name.ToInt64();
                if (text < names || text > end-2 || (text-start)%2 != 0) throw new ArgumentException("Invalid GPU instance name pointer");
                int length=0;
                while (text+(long)length*2 <= end-2 && Marshal.ReadInt16(item.Name,length*2) != 0) length++;
                if (text+(long)length*2 > end-2) throw new ArgumentException("Unterminated GPU instance name");
                output.Add(new Sample { Name=Marshal.PtrToStringUni(item.Name,length), Percent=item.Value.Percent, Status=item.Value.Status });
            }
            return output.ToArray();
        }
        public void Dispose() {
            if (query != IntPtr.Zero) { PdhCloseQuery(query); query=IntPtr.Zero; counter=IntPtr.Zero; }
        }
    }
}
