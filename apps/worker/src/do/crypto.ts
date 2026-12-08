export interface VaultSecretEnv {
  VAULT_ENCRYPTION_KEY?: string;
  PROVIDER_ENCRYPTION_KEY?: string;
  SESSION_SIGNING_SECRET?: string;
  BETTER_AUTH_SECRET?: string;
}

const TEXT_ENCODER = new TextEncoder();

function bytesToBase64Url(bytes: Uint8Array<ArrayBuffer>): string {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary)
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/g, "");
}

function base64UrlToBytes(value: string): Uint8Array<ArrayBuffer> {
  if (!/^[A-Za-z0-9_-]*$/.test(value)) {
    throw new Error("Invalid base64url credential envelope");
  }
  const paddingLength = (4 - (value.length % 4)) % 4;
  const padded = value.replace(/-/g, "+").replace(/_/g, "/") +
    "=".repeat(paddingLength);
  const binary = atob(padded);
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }
  return bytes;
}

export function providerCredentialAadV2(
  userId: string,
  provider: string,
): Uint8Array<ArrayBuffer> {
  return new Uint8Array(
    TEXT_ENCODER.encode(
      `paincave:user-vault:v2:${userId}:${provider}`,
    ),
  );
}

export async function deriveVaultKeyV2(
  env: object,
): Promise<CryptoKey> {
  const values = env as Record<string, unknown>;
  const secret = [ 
    values.VAULT_ENCRYPTION_KEY,
    values.PROVIDER_ENCRYPTION_KEY,
    values.SESSION_SIGNING_SECRET,
    values.BETTER_AUTH_SECRET,
  ].find((value): value is string =>
    typeof value === "string" && value.trim().length > 0
  );
  if (!secret || secret.trim().length === 0) {
    throw new Error("Vault encryption key is not configured");
  }
  const material = TEXT_ENCODER.encode(
    `paincave:user-vault:v2:${secret}`,
  );
  const digest = await crypto.subtle.digest("SHA-256", material);
  return crypto.subtle.importKey(
    "raw",
    digest,
    { name: "AES-GCM" },
    false,
    ["encrypt", "decrypt"],
  );
}

export async function encryptProviderCredentialsV2(
  env: object,
  userId: string,
  provider: string,
  credentials: unknown,
): Promise<string> {
  const serialized = JSON.stringify(credentials);
  if (serialized === undefined) {
    throw new Error("Provider credentials cannot be serialized");
  }
  const key = await deriveVaultKeyV2(env);
  const iv = crypto.getRandomValues(
    new Uint8Array(12),
  ) as Uint8Array<ArrayBuffer>;
  const aad = providerCredentialAadV2(userId, provider);
  const plaintext = new Uint8Array(
    TEXT_ENCODER.encode(serialized),
  );
  const ciphertext = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv, additionalData: aad, tagLength: 128 },
    key,
    plaintext,
  );
  const ciphertextBytes: Uint8Array<ArrayBuffer> =
    new Uint8Array(ciphertext);
  return `v2.${bytesToBase64Url(iv)}.${bytesToBase64Url(
    ciphertextBytes,
  )}`;
}

export async function decryptProviderCredentialsV2(
  env: object,
  userId: string,
  provider: string,
  envelope: string,
): Promise<unknown> {
  if (!envelope.startsWith("v2.")) {
    throw new Error("Unsupported provider credential encryption version");
  }
  const parts = envelope.slice(3).split(".");
  if (parts.length !== 2) {
    throw new Error("Invalid provider credential encryption envelope");
  }
  const iv = base64UrlToBytes(parts[0] ?? "");
  const ciphertext = base64UrlToBytes(parts[1] ?? "");
  if (iv.byteLength !== 12) {
    throw new Error("Invalid provider credential IV");
  }
  const key = await deriveVaultKeyV2(env);
  const plaintext = await crypto.subtle.decrypt(
    {
      name: "AES-GCM",
      iv,
      additionalData: providerCredentialAadV2(userId, provider),
      tagLength: 128,
    },
    key,
    ciphertext,
  );
  const decoded: unknown = JSON.parse(new TextDecoder().decode(plaintext));
  return decoded;
}

export const encryptProviderSecretV2 = encryptProviderCredentialsV2;
export const decryptProviderSecretV2 = decryptProviderCredentialsV2;
