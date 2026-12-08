def main() -> None:
    m: dict[str, int] = {}
    for i in range(100_000):
        m[f"k_{i}"] = i
    total = 0
    for j in range(100_000):
        total += m.get(f"k_{j}", 0)
    print(total)

if __name__ == "__main__":
    main()
