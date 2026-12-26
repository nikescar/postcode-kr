import { describe, it, expect, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, waitFor } from "@testing-library/vue";
import { flushPromises } from "@vue/test-utils";
import PostcodeSearch from "./PostcodeSearch.vue";

vi.mock("@nikescar/postcode-kr-core", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@nikescar/postcode-kr-core")>();
  const fakeRecs = [
    { z: "06000", s: "서울특별시", g: "강남구", e: "", r: "테헤란로", u: "0", b: "123", bs: "0", n: "", d: "역삼동", ri: "", h: "역삼1동", m: "0", l: "45", ls: "0" },
    { z: "06001", s: "서울특별시", g: "강남구", e: "", r: "테헤란로", u: "0", b: "124", bs: "0", n: "", d: "역삼동", ri: "", h: "역삼1동", m: "0", l: "46", ls: "0" },
  ];
  return {
    ...actual,
    fetchManifest: vi.fn().mockResolvedValue({ seoul: ["강남구", "서초구"] }),
    fetchSigungu: vi.fn().mockResolvedValue(fakeRecs),
  };
});

beforeEach(() => { vi.clearAllMocks(); });

describe("PostcodeSearch (Vue)", () => {
  it("renders sido select", () => {
    render(PostcodeSearch, { props: { repo: "test/repo", onSelect: vi.fn() } });
    expect(screen.getByRole("combobox", { name: /시도/i })).toBeDefined();
  });

  it("sigungu select is disabled initially", () => {
    render(PostcodeSearch, { props: { repo: "test/repo", onSelect: vi.fn() } });
    const sg = screen.getByRole("combobox", { name: /시군구/i });
    expect((sg as HTMLSelectElement).disabled).toBe(true);
  });

  it("populates sigungu options after sido selection", async () => {
    render(PostcodeSearch, { props: { repo: "test/repo", onSelect: vi.fn() } });
    fireEvent.change(screen.getByRole("combobox", { name: /시도/i }), {
      target: { value: "seoul" },
    });
    await waitFor(() =>
      expect(screen.getByRole("option", { name: "강남구" })).toBeDefined()
    );
  });

  it("enables search input after sigungu selection", async () => {
    render(PostcodeSearch, { props: { repo: "test/repo", onSelect: vi.fn() } });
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
    render(PostcodeSearch, { props: { repo: "test/repo", onSelect: vi.fn() } });
    fireEvent.change(screen.getByRole("combobox", { name: /시도/i }), { target: { value: "seoul" } });
    await waitFor(() => screen.getByRole("option", { name: "강남구" }));
    fireEvent.change(screen.getByRole("combobox", { name: /시군구/i }), { target: { value: "강남구" } });
    await waitFor(() => expect((screen.getByRole("searchbox") as HTMLInputElement).disabled).toBe(false));
    fireEvent.input(screen.getByRole("searchbox"), { target: { value: "테헤란" } });
    await new Promise(r => setTimeout(r, 220));
    await flushPromises();
    await waitFor(() => expect(screen.getAllByRole("listitem").length).toBeGreaterThan(0));
  });

  it("emits select event when result clicked", async () => {
    const onSelect = vi.fn();
    render(PostcodeSearch, { props: { repo: "test/repo", onSelect } });
    fireEvent.change(screen.getByRole("combobox", { name: /시도/i }), { target: { value: "seoul" } });
    await waitFor(() => screen.getByRole("option", { name: "강남구" }));
    fireEvent.change(screen.getByRole("combobox", { name: /시군구/i }), { target: { value: "강남구" } });
    await waitFor(() => expect((screen.getByRole("searchbox") as HTMLInputElement).disabled).toBe(false));
    fireEvent.input(screen.getByRole("searchbox"), { target: { value: "테헤란" } });
    await new Promise(r => setTimeout(r, 220));
    await flushPromises();
    await waitFor(() => screen.getAllByRole("listitem").length > 0);
    fireEvent.click(screen.getAllByRole("listitem")[0]);
    expect(onSelect).toHaveBeenCalledWith(expect.objectContaining({ z: expect.stringMatching(/^060/) }));
  });
});
