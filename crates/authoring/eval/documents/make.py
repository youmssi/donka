"""Writes the reader evaluation documents (DNK-121): a table-heavy policy with text, a scanned
procedure with no text, and a photographed page. Run from this folder with Pillow and reportlab:
`python3 make.py`. The policies and every name in them are invented. The files are committed, so
results compare against the same bytes; change them only with a reason in the commit."""

import io
import random

from PIL import Image, ImageDraw, ImageFilter, ImageFont
from reportlab.lib import colors
from reportlab.lib.pagesizes import A4
from reportlab.lib.styles import getSampleStyleSheet
from reportlab.platypus import Paragraph, SimpleDocTemplate, Spacer, Table, TableStyle

FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
BOLD = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"


def tables():
    out = io.BytesIO()
    doc = SimpleDocTemplate(out, pagesize=A4, title="Grille de crédit salarié", author="Banque fictive")
    styles = getSampleStyleSheet()
    grid = TableStyle([("GRID", (0, 0), (-1, -1), 0.5, colors.black), ("BACKGROUND", (0, 0), (-1, 0), colors.lightgrey)])
    story = [
        Paragraph("Grille de crédit salarié", styles["Title"]),
        Paragraph("Article 1 - Montant maximal selon le revenu", styles["Heading2"]),
        Paragraph("Le montant accordé dépend du revenu mensuel net du demandeur.", styles["BodyText"]),
        Table(
            [
                ["Revenu mensuel net (GNF)", "Montant maximal (GNF)", "Décision"],
                ["Moins de 1 500 000", "0", "Refus"],
                ["1 500 000 à 3 000 000", "10 000 000", "Accord"],
                ["3 000 001 à 6 000 000", "25 000 000", "Accord"],
                ["Plus de 6 000 000", "40 000 000", "Comité"],
            ],
            style=grid,
        ),
        Spacer(1, 18),
        Paragraph("Article 2 - Taux selon la durée", styles["Heading2"]),
        Paragraph("Le taux annuel dépend de la durée du prêt, en mois.", styles["BodyText"]),
        Table(
            [
                ["Durée (mois)", "Taux annuel", "Assurance"],
                ["6 à 12", "14 %", "Facultative"],
                ["13 à 24", "16 %", "Obligatoire"],
                ["25 à 36", "18 %", "Obligatoire"],
            ],
            style=grid,
        ),
        Spacer(1, 18),
        Paragraph("Article 3 - Âge", styles["Heading2"]),
        Paragraph("Le demandeur a entre 21 et 60 ans à la date de la demande.", styles["BodyText"]),
    ]
    doc.build(story)
    with open("tables/policy.pdf", "wb") as f:
        f.write(out.getvalue())


SCAN_PAGES = [
    [
        ("Procédure de microcrédit agricole", BOLD, 34),
        ("", FONT, 20),
        ("Article 1 - Bénéficiaires", BOLD, 26),
        ("Le crédit est réservé aux membres d'une coopérative", FONT, 22),
        ("agréée depuis au moins 12 mois.", FONT, 22),
        ("", FONT, 20),
        ("Article 2 - Montant", BOLD, 26),
        ("Le montant est compris entre 500 000 GNF et", FONT, 22),
        ("5 000 000 GNF par campagne.", FONT, 22),
    ],
    [
        ("Article 3 - Garantie", BOLD, 26),
        ("Au-delà de 2 000 000 GNF, une caution solidaire", FONT, 22),
        ("de deux membres de la coopérative est exigée.", FONT, 22),
        ("", FONT, 20),
        ("Article 4 - Retards", BOLD, 26),
        ("Un retard de plus de 30 jours sur un crédit", FONT, 22),
        ("précédent entraîne un refus.", FONT, 22),
    ],
]


def scanned_page(lines, seed):
    rng = random.Random(seed)
    page = Image.new("L", (1240, 1754), 250)
    draw = ImageDraw.Draw(page)
    y = 140
    for text, font, size in lines:
        draw.text((120, y), text, fill=25, font=ImageFont.truetype(font, size))
        y += int(size * 1.9)
    # A scanner's tilt, blur and speckles.
    page = page.rotate(rng.uniform(-1.2, 1.2), fillcolor=250, resample=Image.BICUBIC)
    page = page.filter(ImageFilter.GaussianBlur(0.6))
    pixels = page.load()
    for _ in range(4000):
        pixels[rng.randrange(page.width), rng.randrange(page.height)] = rng.choice((40, 200))
    return page.convert("RGB")


def scanned():
    pages = [scanned_page(lines, i) for i, lines in enumerate(SCAN_PAGES)]
    # Pillow writes each page as a JPEG picture (DCTDecode) with no text: what a scanner gives.
    pages[0].save("scanned/policy.pdf", save_all=True, append_images=pages[1:], resolution=150, quality=70)


def photo():
    page = scanned_page(
        [
            ("KYC - pièces demandées", BOLD, 34),
            ("", FONT, 20),
            ("Article 1 - Identité", BOLD, 26),
            ("Une pièce d'identité en cours de validité.", FONT, 22),
            ("Article 2 - Adresse", BOLD, 26),
            ("Un justificatif de domicile de moins de 3 mois.", FONT, 22),
        ],
        7,
    )
    page.resize((620, 877)).save("photo/page.jpg", quality=75)


if __name__ == "__main__":
    import os

    for folder in ("tables", "scanned", "photo"):
        os.makedirs(folder, exist_ok=True)
    tables()
    scanned()
    photo()
