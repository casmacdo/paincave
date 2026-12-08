export interface FitFixtureSample {
  t_s: number;
  watts?: number | null;
  hr_bpm?: number | null;
  cadence_rpm?: number | null;
  speed_kph?: number | null;
  distance_m?: number | null;
  elevation_m?: number | null;
}

const FIT_CRC_TABLE = [
  0x0000, 0xcc01, 0xd801, 0x1400, 0xf001, 0x3c00, 0x2800, 0xe401, 0xa001,
  0x6c00, 0x7800, 0xb401, 0x5000, 0x9c01, 0x8801, 0x4400,
] as const;

function fitCrc16(bytes: Uint8Array, start = 0, end = bytes.length): number {
  let crc = 0;
  for (let i = start; i < end; i++) {
    const byte = bytes[i] ?? 0;
    let tmp = FIT_CRC_TABLE[crc & 0x0f] ?? 0;
    crc = ((crc >> 4) & 0x0fff) ^ tmp ^ (FIT_CRC_TABLE[byte & 0x0f] ?? 0);
    tmp = FIT_CRC_TABLE[crc & 0x0f] ?? 0;
    crc = ((crc >> 4) & 0x0fff) ^ tmp ^ (FIT_CRC_TABLE[(byte >> 4) & 0x0f] ?? 0);
  }
  return crc & 0xffff;
}

class ByteWriter {
  private readonly chunks: number[] = [];

  u8(value: number): void {
    this.chunks.push(value & 0xff);
  }

  u16le(value: number): void {
    this.chunks.push(value & 0xff, (value >>> 8) & 0xff);
  }

  u32le(value: number): void {
    this.chunks.push(
      value & 0xff,
      (value >>> 8) & 0xff,
      (value >>> 16) & 0xff,
      (value >>> 24) & 0xff,
    );
  }

  ascii(text: string): void {
    for (let i = 0; i < text.length; i++) {
      this.chunks.push(text.charCodeAt(i) & 0xff);
    }
  }

  toUint8Array(): Uint8Array {
    return Uint8Array.from(this.chunks);
  }
}

function writeFieldDef(
  w: ByteWriter,
  fieldNum: number,
  size: number,
  baseType: number,
): void {
  w.u8(fieldNum);
  w.u8(size);
  w.u8(baseType);
}

export function encodeSamplesToFit(
  sport: "cycling" | "running",
  samples: readonly FitFixtureSample[],
): Uint8Array {
  const baseTs = 1_100_000_000;
  const lastSample = samples[samples.length - 1];
  const elapsedS = lastSample ? Math.round(lastSample.t_s) : 0;
  const totalDistanceM = lastSample?.distance_m ?? 0;

  const data = new ByteWriter();

  // Definition for Session (local 0, global 18)
  data.u8(0x40);
  data.u8(0);
  data.u8(0); // little-endian
  data.u16le(18);
  data.u8(5);
  writeFieldDef(data, 2, 4, 0x86); // start_time u32
  writeFieldDef(data, 5, 1, 0x00); // sport enum u8
  writeFieldDef(data, 7, 4, 0x86); // total_elapsed_time u32 (ms)
  writeFieldDef(data, 8, 4, 0x86); // total_timer_time u32 (ms)
  writeFieldDef(data, 9, 4, 0x86); // total_distance u32 (cm)

  // Session data (local 0)
  data.u8(0x00);
  data.u32le(baseTs);
  data.u8(sport === "running" ? 1 : 2);
  data.u32le(elapsedS * 1000);
  data.u32le(elapsedS * 1000);
  data.u32le(Math.round(totalDistanceM * 100));

  // Definition for Record (local 1, global 20)
  data.u8(0x41);
  data.u8(0);
  data.u8(0); // little-endian
  data.u16le(20);
  data.u8(7);
  writeFieldDef(data, 253, 4, 0x86); // timestamp u32
  writeFieldDef(data, 2, 2, 0x84); // altitude u16
  writeFieldDef(data, 3, 1, 0x02); // heart_rate u8
  writeFieldDef(data, 4, 1, 0x02); // cadence u8
  writeFieldDef(data, 5, 4, 0x86); // distance u32 (cm)
  writeFieldDef(data, 6, 2, 0x84); // speed u16 (mm/s)
  writeFieldDef(data, 7, 2, 0x84); // power u16

  for (const sample of samples) {
    data.u8(0x01);
    data.u32le(baseTs + Math.round(sample.t_s));
    const altitude =
      sample.elevation_m != null
        ? Math.max(0, Math.min(0xfffe, Math.round((sample.elevation_m + 500) * 5)))
        : 0xffff;
    data.u16le(altitude);
    const hr =
      sample.hr_bpm != null
        ? Math.max(0, Math.min(0xfe, Math.round(sample.hr_bpm)))
        : 0xff;
    data.u8(hr);
    const cadence =
      sample.cadence_rpm != null
        ? Math.max(0, Math.min(0xfe, Math.round(sample.cadence_rpm)))
        : 0xff;
    data.u8(cadence);
    const distance =
      sample.distance_m != null
        ? Math.max(0, Math.round(sample.distance_m * 100))
        : 0xffffffff;
    data.u32le(distance);
    const speed =
      sample.speed_kph != null
        ? Math.max(0, Math.min(0xfffe, Math.round((sample.speed_kph / 3.6) * 1000)))
        : 0xffff;
    data.u16le(speed);
    const watts =
      sample.watts != null
        ? Math.max(0, Math.min(0xfffe, Math.round(sample.watts)))
        : 0xffff;
    data.u16le(watts);
  }

  const payload = data.toUint8Array();
  const header = new ByteWriter();
  header.u8(14);
  header.u8(0x20);
  header.u16le(0x0846);
  header.u32le(payload.length);
  header.ascii(".FIT");
  const headerPrefix = header.toUint8Array();
  const headerCrc = fitCrc16(headerPrefix);

  const out = new Uint8Array(14 + payload.length + 2);
  out.set(headerPrefix, 0);
  out[12] = headerCrc & 0xff;
  out[13] = (headerCrc >>> 8) & 0xff;
  out.set(payload, 14);
  const fileCrc = fitCrc16(out, 0, 14 + payload.length);
  out[14 + payload.length] = fileCrc & 0xff;
  out[14 + payload.length + 1] = (fileCrc >>> 8) & 0xff;
  return out;
}
