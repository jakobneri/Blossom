// WebAuthn im Browser: Umwandlung zwischen base64url und Binärwerten. Gemeinsam für Anmeldung und Einstellungen.
type Post = <T>(path: string, body?: unknown) => Promise<T>

interface Options {
  challenge_id: string
  public_key: Record<string, unknown>
}

const toBuf = (s: string): ArrayBuffer => {
  const b = atob(s.replace(/-/g, '+').replace(/_/g, '/'))
  const out = new Uint8Array(b.length)
  for (let i = 0; i < b.length; i++) out[i] = b.charCodeAt(i)
  return out.buffer
}
const toB64 = (b: ArrayBuffer): string => btoa(String.fromCharCode(...new Uint8Array(b))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '')

type Desc = { id: string }
function decode(pk: Record<string, unknown>): PublicKeyCredentialCreationOptions & PublicKeyCredentialRequestOptions {
  const out = { ...pk } as Record<string, unknown>
  out.challenge = toBuf(pk.challenge as string)
  const user = pk.user as { id: string } | undefined
  if (user) out.user = { ...user, id: toBuf(user.id) }
  for (const k of ['excludeCredentials', 'allowCredentials']) {
    const list = pk[k] as Desc[] | undefined
    if (list) out[k] = list.map((d) => ({ ...d, id: toBuf(d.id) }))
  }
  return out as never
}

export const passkeysSupported = () => typeof window !== 'undefined' && 'PublicKeyCredential' in window

/** Registriert diesen Browser oder dieses Gerät als Passkey (eingeloggt). */
export async function registerPasskey<T>(post: Post, name: string): Promise<T> {
  const opts = await post<Options>('/session/passkey/register/begin')
  const cred = (await navigator.credentials.create({ publicKey: decode(opts.public_key) })) as PublicKeyCredential | null
  if (!cred) throw new Error('cancelled')
  const r = cred.response as AuthenticatorAttestationResponse
  return post<T>('/session/passkey/register/finish', {
    challenge_id: opts.challenge_id,
    name: name.trim() || undefined,
    client_data_json: toB64(r.clientDataJSON),
    attestation_object: toB64(r.attestationObject),
  })
}

/** Anmeldung mit Passkey ohne Konto-Angabe; setzt das Session-Cookie und gibt die Sitzung zurück. */
export async function signInWithPasskey<T>(post: Post): Promise<T> {
  const opts = await post<Options>('/session/passkey/login/begin')
  const cred = (await navigator.credentials.get({ publicKey: decode(opts.public_key) })) as PublicKeyCredential | null
  if (!cred) throw new Error('cancelled')
  const r = cred.response as AuthenticatorAssertionResponse
  return post<T>('/session/passkey/login/finish', {
    challenge_id: opts.challenge_id,
    credential_id: toB64(cred.rawId),
    client_data_json: toB64(r.clientDataJSON),
    authenticator_data: toB64(r.authenticatorData),
    signature: toB64(r.signature),
  })
}
