import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ApiError } from "../services/api";
import * as apiClient from "../services/api";
import { AuthPage } from "./auth";

afterEach(() => {
  vi.restoreAllMocks();
});

describe("auth", () => {
  it("reveals one-time-code input when login returns totp_required and submits totp_code", async () => {
    const mutateSpy = vi
      .spyOn(apiClient, "mutate")
      .mockRejectedValueOnce(
        new ApiError(
          401,
          "totp_required",
          "Enter the 6-digit authenticator code or a recovery code",
        ),
      )
      .mockResolvedValueOnce({ csrf: "c", administrator: false } as never);
    const onSuccess = vi.fn();

    render(<AuthPage onSuccess={onSuccess} />);

    fireEvent.change(screen.getByLabelText("User name"), {
      target: { value: "alice" },
    });
    fireEvent.change(screen.getByLabelText("Password"), {
      target: { value: "correct-horse-battery" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Sign in" }));

    const codeInput = await screen.findByLabelText(
      /Authenticator or recovery code/,
    );
    expect(codeInput).toHaveAttribute("autocomplete", "one-time-code");

    fireEvent.change(codeInput, { target: { value: "123456" } });
    fireEvent.click(screen.getByRole("button", { name: "Verify and sign in" }));

    await waitFor(() =>
      expect(mutateSpy).toHaveBeenLastCalledWith("/auth/login", {
        username: "alice",
        password: "correct-horse-battery",
        administrative: true,
        totp_code: "123456",
      }),
    );
    expect(onSuccess).toHaveBeenCalledTimes(1);
  });
});
