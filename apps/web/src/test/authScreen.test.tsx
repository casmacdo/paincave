import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { I18nextProvider } from "react-i18next";
import { afterEach, describe, expect, it, vi } from "vitest";

import { AuthScreen } from "../components/AuthScreen";
import { apiClient } from "../lib/api";
import i18next from "../lib/i18n";

describe("AuthScreen", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("completes local preview sign-in without reloading the document", async () => {
    const onAuthenticated = vi.fn();
    const localPreview = vi
      .spyOn(apiClient, "startLocalPreviewLogin")
      .mockResolvedValue({
        ok: true,
        authenticated: true,
        user: {
          id: "local-preview",
          name: "Local Preview",
          email: "local-preview@localhost",
        },
      });

    render(
      <I18nextProvider i18n={i18next}>
        <AuthScreen
          authState={{
            authenticated: false,
            configured: true,
            local_preview: true,
            providers: { google: true },
          }}
          onAuthenticated={onAuthenticated}
        />
      </I18nextProvider>,
    );

    fireEvent.click(
      screen.getByRole("button", { name: "Continuer avec l'aperçu local" }),
    );

    await waitFor(() => expect(onAuthenticated).toHaveBeenCalledTimes(1));
    expect(localPreview).toHaveBeenCalledTimes(1);
  });

  it("uses the sanitized return path for Google OAuth", async () => {
    window.history.pushState({}, "", "/trainer/ride?returnTo=%2Ftrainer%2Fbridge");
    const googleSignIn = vi
      .spyOn(apiClient, "startGoogleSignIn")
      .mockResolvedValue({ url: "https://accounts.example.test/sign-in" });

    render(
      <I18nextProvider i18n={i18next}>
        <AuthScreen
          authState={{
            authenticated: false,
            configured: true,
            local_preview: false,
            providers: { google: true },
          }}
          onAuthenticated={vi.fn()}
        />
      </I18nextProvider>,
    );

    fireEvent.click(
      screen.getByRole("button", { name: "Continuer avec Google" }),
    );

    await waitFor(() => expect(googleSignIn).toHaveBeenCalledWith("/trainer/bridge"));
  });
});
