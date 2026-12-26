import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor, act } from "@testing-library/react";
import { PostcodeSearch } from "./PostcodeSearch.js";
import type { PostcodeRecord } from "@nikescar/postcode-kr-core";

vi.mock("@nikescar/postcode-kr-core", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@nikescar/postcode-kr-core")>();
  const fakeRecs = [
    { z: "06000", s: "서울특별시", g: "강남구", e: "", r: "테헤란로", u: "0", b: "123", bs: "0", n: "", d: "역삼동", ri: "", h: "역삼1동", m: "0", l: "45", ls: "0" },
    { z: "06001", s: "서울특별시", g: "강남구", e: "", r: "테헤란로", u: "0", b: "124", bs: "0", n: "", d: "역삼동", ri: "", h: "역삼1동", m: "0", l: "46", ls: "0" },
    { z: "06002", s: "서울특별시", g: "강남구", e: "", r: "테헤란로", u: "0", b: "125", bs: "0", n: "", d: "역삼동", ri: "", h: "역삼1동", m: "0", l: "47", ls: "0" },
  ];
  return {
    ...actual,
    fetchManifest: vi.fn().mockResolvedValue({ seoul: ["강남구", "서초구"] }),
    fetchSigungu: vi.fn().mockResolvedValue(fakeRecs),
  };
});

beforeEach(() => { vi.clearAllMocks(); });

describe("PostcodeSearch", () => {
  it("renders sido select", () => {
    render(<PostcodeSearch repo="test/repo" onSelect={vi.fn()} />);
    expect(screen.getByRole("combobox", { name: /시도/i })).toBeDefined();
  });

  it("sigungu select is disabled until sido chosen", () => {
    render(<PostcodeSearch repo="test/repo" onSelect={vi.fn()} />);
    const sg = screen.getByRole("combobox", { name: /시군구/i });
    expect((sg as HTMLSelectElement).disabled).toBe(true);
  });

  it("populates sigungu options after sido selection", async () => {
    render(<PostcodeSearch repo="test/repo" onSelect={vi.fn()} />);
    fireEvent.change(screen.getByRole("combobox", { name: /시도/i }), {
      target: { value: "seoul" },
    });
    await waitFor(() =>
      expect(screen.getByRole("option", { name: "강남구" })).toBeDefined()
    );
  });

  it("loads data and enables search after sigungu selection", async () => {
    render(<PostcodeSearch repo="test/repo" onSelect={vi.fn()} />);
    fireEvent.change(screen.getByRole("combobox", { name: /시도/i }), {
      target: { value: "seoul" },
    });
    await waitFor(() => screen.getByRole("option", { name: "강남구" }));
    fireEvent.change(screen.getByRole("combobox", { name: /시군구/i }), {
      target: { value: "강남구" },
    });
    await waitFor(() =>
      expect((screen.getByRole("searchbox") as HTMLInputElement).disabled).toBe(false)
    );
  });

  it("shows results after typing a query", async () => {
    render(<PostcodeSearch repo="test/repo" onSelect={vi.fn()} />);
    fireEvent.change(screen.getByRole("combobox", { name: /시도/i }), {
      target: { value: "seoul" },
    });
    await waitFor(() => screen.getByRole("option", { name: "강남구" }));
    fireEvent.change(screen.getByRole("combobox", { name: /시군구/i }), {
      target: { value: "강남구" },
    });
    await waitFor(() =>
      expect((screen.getByRole("searchbox") as HTMLInputElement).disabled).toBe(false)
    );
    await act(async () => {
      fireEvent.change(screen.getByRole("searchbox"), { target: { value: "테헤란" } });
      await new Promise(r => setTimeout(r, 220)); // wait debounce
    });
    await waitFor(() =>
      expect(screen.getAllByRole("listitem").length).toBeGreaterThan(0)
    );
  });

  it("calls onSelect with the record when result clicked", async () => {
    const onSelect = vi.fn();
    render(<PostcodeSearch repo="test/repo" onSelect={onSelect} />);
    fireEvent.change(screen.getByRole("combobox", { name: /시도/i }), {
      target: { value: "seoul" },
    });
    await waitFor(() => screen.getByRole("option", { name: "강남구" }));
    fireEvent.change(screen.getByRole("combobox", { name: /시군구/i }), {
      target: { value: "강남구" },
    });
    await waitFor(() =>
      expect((screen.getByRole("searchbox") as HTMLInputElement).disabled).toBe(false)
    );
    await act(async () => {
      fireEvent.change(screen.getByRole("searchbox"), { target: { value: "테헤란" } });
      await new Promise(r => setTimeout(r, 220));
    });
    await waitFor(() => screen.getAllByRole("listitem").length > 0);
    fireEvent.click(screen.getAllByRole("listitem")[0]);
    expect(onSelect).toHaveBeenCalledWith(expect.objectContaining({ z: expect.stringMatching(/^060/) }));
  });
});
