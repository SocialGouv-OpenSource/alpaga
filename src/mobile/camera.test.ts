// Photos de l’appareil photo d’Android (#383) : copiées en mémoire dès leur arrivée, puis
// effacées du téléphone par le pont de MainActivity.

import { afterEach, describe, expect, it, vi } from "vitest";
import { takeCameraPhotos } from "./camera";

const PHOTO = "JPEG_20261214_221500_8123456789012345678.jpg";

/** Le pont d’Android, simulé : il compte les effacements demandés. */
function pont() {
  const clearPhotos = vi.fn();
  vi.stubGlobal("window", { AlpagaAndroid: { clearPhotos } });
  return clearPhotos;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("takeCameraPhotos (#383)", () => {
  it("une photo prise passe en mémoire, sous un nom lisible (#336), puis le dossier des photos est effacé", async () => {
    const clearPhotos = pont();
    const photo = new File([new Uint8Array([1, 2, 3])], PHOTO, { type: "image/jpeg", lastModified: 42 });
    const pdf = new File(["%PDF"], "rapport.pdf", { type: "application/pdf" });
    const [copie, autre] = await takeCameraPhotos([photo, pdf], 100, true);
    expect(copie).not.toBe(photo);
    expect([copie.name, copie.type, copie.lastModified]).toEqual(["Photo 2026-12-14 22.15.00.jpg", "image/jpeg", 42]);
    expect([...new Uint8Array(await copie.arrayBuffer())]).toEqual([1, 2, 3]);
    expect(autre).toBe(pdf);
    expect(clearPhotos).toHaveBeenCalledOnce();
  });

  it("une photo plus grosse que la limite n’est pas lue, mais le dossier est vidé", async () => {
    const clearPhotos = pont();
    const photo = new File([new Uint8Array(200)], PHOTO, { type: "image/jpeg" });
    const lue = vi.spyOn(photo, "arrayBuffer");
    const [gardee] = await takeCameraPhotos([photo], 100, true);
    expect(gardee).toBe(photo);
    expect(lue).not.toHaveBeenCalled();
    expect(clearPhotos).toHaveBeenCalledOnce();
  });

  it("une photo illisible reste : le dossier n’est pas vidé", async () => {
    const clearPhotos = pont();
    const photo = new File([new Uint8Array(3)], PHOTO, { type: "image/jpeg" });
    vi.spyOn(photo, "arrayBuffer").mockRejectedValue(new Error("fichier introuvable"));
    const [gardee] = await takeCameraPhotos([photo], 100, true);
    expect(gardee).toBe(photo);
    expect(clearPhotos).not.toHaveBeenCalled();
  });

  it("sans photo prise, ou hors d’Android, rien ne change", async () => {
    const clearPhotos = pont();
    const image = new File([new Uint8Array(3)], "IMG_2041.jpg", { type: "image/jpeg" });
    expect(await takeCameraPhotos([image], 100, true)).toEqual([image]);
    const photo = new File([new Uint8Array(3)], PHOTO, { type: "image/jpeg" });
    expect(await takeCameraPhotos([photo], 100, false)).toEqual([photo]);
    expect(clearPhotos).not.toHaveBeenCalled();
  });
});
