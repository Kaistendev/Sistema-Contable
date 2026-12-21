export type ErrorPayload = { message?: string };

export async function request<T>(
  baseUrl: string,
  path: string,
  token: string | null,
  init: RequestInit = {},
): Promise<T> {
  const headers = new Headers(init.headers);
  if (init.body && !headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }
  if (token) headers.set("Authorization", `Bearer ${token}`);

  let response: Response;
  try {
    response = await fetch(`${baseUrl.replace(/\/$/, "")}${path}`, { ...init, headers });
  } catch {
    throw new Error("No se pudo conectar con el servidor. Verifica la dirección y la red local.");
  }

  if (!response.ok) {
    const body = (await response.json().catch(() => ({}))) as ErrorPayload;
    throw new Error(`${body.message ?? "La solicitud falló."} (${response.status}: ${path})`);
  }
  if (response.status === 204) return undefined as T;
  return (await response.json()) as T;
}